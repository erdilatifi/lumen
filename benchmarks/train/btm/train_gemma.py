import json
import math
import random
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import llama
import prompted_dev

BASE = ("google/gemma-4-E4B-it-qat-q4_0-unquantized", "476025a01dbf99361c062bbeca3d6a76bb4c4566")
NAME = "btm-b1-gemma-s0"
PACKAGES = ["transformers==5.27.1", "peft==0.22.0", "bitsandbytes==0.51.0", "accelerate", "gguf", "sentencepiece"]
TARGETS = ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"]
TOWERS = r".*(vision_tower|audio_tower|embed_vision|embed_audio).*"
SEED = 0
RANK, ALPHA = 16, 32
RATE, WARMUP = 1e-4, 0.05
MICRO = 8
LONGEST = 1800
LIMIT = 24000
STOP_HOURS = 10.0
SAVE_SECONDS = 1800
DTYPE = "float16"
TRIAL = False
TRIAL_STEPS = 6
MERGED, DATA = Path("/tmp/merged"), Path("/tmp/rows.jsonl")


def examples(rows: list[dict[str, Any]], limit: int) -> list[tuple[str, int]]:
    rng = random.Random(SEED)
    sides = [[r for r in rows if r["label"] == label] for label in (0, 1)]
    each = min(limit // 2, *map(len, sides))
    chosen = [r for side in sides for r in rng.sample(side, each)]
    rng.shuffle(chosen)
    return [(prompted_dev.PROMPTS["parts"].format(document=r["premise"], claim=r["claim"]), r["label"]) for r in chosen]


def share(count: int, rank: int, ranks: int) -> list[list[int]]:
    size = MICRO * ranks
    whole = count - count % size
    return [list(range(at + rank, at + size, ranks)) for at in range(0, whole, size)]


def rate(step: int, steps: int) -> float:
    warm = max(1, round(WARMUP * steps))
    if step < warm:
        return RATE * (step + 1) / warm
    return RATE * 0.5 * (1 + math.cos(math.pi * (step - warm) / max(1, steps - warm)))


def load(quantised: Any, dtype: Any, device: Any) -> Any:
    from transformers import AutoModelForMultimodalLM

    return AutoModelForMultimodalLM.from_pretrained(
        BASE[0], revision=BASE[1], quantization_config=quantised, dtype=dtype, device_map=device
    )


def answers(tokenizer: Any) -> list[int]:
    found = [tokenizer.encode(word, add_special_tokens=False) for word in ("no", "yes")]
    if any(len(ids) != 1 for ids in found):
        raise SystemExit(f"an answer is not one token: {found}")
    return [ids[0] for ids in found]


def train(rank: int, ranks: int, kind: str, out: Path) -> None:
    import torch
    import torch.distributed as spread
    from peft import LoraConfig, get_peft_model
    from transformers import AutoTokenizer, BitsAndBytesConfig

    started = time.time()
    torch.cuda.set_device(rank)
    spread.init_process_group("nccl", init_method="tcp://127.0.0.1:29511", rank=rank, world_size=ranks)
    torch.manual_seed(SEED)
    dtype = getattr(torch, kind)
    quantised = BitsAndBytesConfig(
        load_in_4bit=True, bnb_4bit_quant_type="nf4", bnb_4bit_use_double_quant=True, bnb_4bit_compute_dtype=dtype
    )
    tokenizer = AutoTokenizer.from_pretrained(BASE[0], revision=BASE[1])
    word = answers(tokenizer)
    model = load(quantised, dtype, {"": rank})
    for parameter in model.parameters():
        parameter.requires_grad = False
    model.gradient_checkpointing_enable(gradient_checkpointing_kwargs={"use_reentrant": False})
    model.enable_input_require_grads()
    model.config.use_cache = False
    model = get_peft_model(model, LoraConfig(
        r=RANK, lora_alpha=ALPHA, lora_dropout=0.0, bias="none", target_modules=TARGETS, exclude_modules=TOWERS,
        task_type="CAUSAL_LM",
    ))
    tuned = [p for p in model.parameters() if p.requires_grad]
    for parameter in tuned:
        parameter.data = parameter.data.float()
    rows = [json.loads(x) for x in DATA.read_text(encoding="utf-8").splitlines()]
    steps = share(len(rows), rank, ranks)
    if TRIAL:
        steps = steps[:TRIAL_STEPS]
    optimiser = torch.optim.AdamW(tuned, lr=RATE, weight_decay=0.01)
    scaler = torch.amp.GradScaler("cuda", enabled=kind == "float16")
    model.train()
    saved = time.time()
    for step, batch in enumerate(steps):
        late = torch.tensor(float(time.time() - started > STOP_HOURS * 3600), device=rank)
        spread.all_reduce(late)
        if late.item():
            print("stopped on the time budget at step", step, "of", len(steps), flush=True)
            break
        total = 0.0
        for at in batch:
            prompt, label = rows[at]
            ids = tokenizer.apply_chat_template(
                [{"role": "user", "content": prompt}], add_generation_prompt=True, enable_thinking=False,
                return_tensors="pt", return_dict=True,
            )["input_ids"][:, -LONGEST:].to(rank)
            with torch.amp.autocast("cuda", dtype=dtype):
                logits = model(input_ids=ids, logits_to_keep=1).logits[:, -1]
            loss = torch.nn.functional.cross_entropy(logits.float(), torch.tensor([word[label]], device=rank))
            scaler.scale(loss / len(batch)).backward()
            total += loss.item() / len(batch)
        for parameter in tuned:
            if parameter.grad is None:
                parameter.grad = torch.zeros_like(parameter)
            spread.all_reduce(parameter.grad)
            parameter.grad /= ranks
        for group in optimiser.param_groups:
            group["lr"] = rate(step, len(steps))
        scaler.unscale_(optimiser)
        torch.nn.utils.clip_grad_norm_(tuned, 1.0)
        scaler.step(optimiser)
        scaler.update()
        optimiser.zero_grad(set_to_none=True)
        if not math.isfinite(total):
            raise SystemExit(f"{kind}: loss is not finite at step {step}")
        if rank == 0 and (TRIAL or step % 20 == 0):
            print(f"{kind} step {step}/{len(steps)} loss {total:.3f} {time.time() - started:.0f}s "
                  f"{torch.cuda.max_memory_allocated() / 2**30:.1f}GB scale {scaler.get_scale():.0f}", flush=True)
        if rank == 0 and time.time() - saved > SAVE_SECONDS:
            model.save_pretrained(out)
            saved = time.time()
    if rank == 0:
        model.save_pretrained(out)
    spread.destroy_process_group()


def fit(kind: str, out: Path) -> bool:
    import multiprocessing

    context = multiprocessing.get_context("fork")
    ranks = 2
    workers = [context.Process(target=train, args=(rank, ranks, kind, out)) for rank in range(ranks)]
    for worker in workers:
        worker.start()
    while any(w.is_alive() for w in workers):
        time.sleep(5)
        if any(w.exitcode for w in workers):
            for worker in workers:
                worker.terminate()
    codes = [w.exitcode for w in workers]
    print(kind, "exit codes", codes, flush=True)
    return codes == [0] * ranks


def merge(adapter: Path) -> None:
    import torch
    from peft import PeftModel
    from transformers import AutoProcessor

    model = PeftModel.from_pretrained(load(None, torch.bfloat16, "cpu"), str(adapter)).merge_and_unload()
    model.save_pretrained(MERGED)
    AutoProcessor.from_pretrained(BASE[0], revision=BASE[1]).save_pretrained(MERGED)


def export(binary: str) -> Path:
    folder = Path(binary).parents[2]
    large, small = Path("/tmp/merged.gguf"), Path(llama.OUT) / f"{NAME}-q4_0.gguf"
    subprocess.run([sys.executable, str(folder / "convert_hf_to_gguf.py"), str(MERGED), "--outfile", str(large),
                    "--outtype", "bf16"], check=True)
    subprocess.run(["cmake", "--build", "build", "-j", "4", "--target", "llama-quantize"], check=True, cwd=folder)
    subprocess.run([str(Path(binary).parent / "llama-quantize"), str(large), str(small), "Q4_0"], check=True)
    return small


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", *PACKAGES], check=True)
    rows = [json.loads(x) for x in next(llama.INPUT.rglob("document-rows.jsonl")).read_text(encoding="utf-8").splitlines()]
    if TRIAL:
        rows = sorted(rows, key=lambda r: len(r["premise"]), reverse=True)[: 40 * MICRO]
    chosen = examples(rows, LIMIT)
    DATA.write_text("".join(json.dumps(x) + "\n" for x in chosen), encoding="utf-8")
    print("examples", len(chosen), "supported", sum(y for _, y in chosen), flush=True)
    adapter = Path(llama.OUT) / NAME
    kinds = ["float16", "bfloat16"] if TRIAL else [DTYPE]
    good = [kind for kind in kinds if fit(kind, adapter)]
    if not good:
        raise SystemExit("training failed")
    merge(adapter)
    model = export(llama.build())
    server = llama.Server("/tmp/llama.cpp/build/bin/llama-server", str(model), 0, 8080, 4, 16384)
    hits = [(server.yes(prompt) or 0.0) >= 0.5 for prompt, _ in chosen[:200]]
    print("DONE formats", good, "agreement on 200 training items",
          sum(h == bool(y) for h, (_, y) in zip(hits, chosen, strict=False)) / len(hits), flush=True)


if __name__ == "__main__":
    main()
