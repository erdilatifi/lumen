import json
import os
import random
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from importlib import metadata
from pathlib import Path
from typing import Any

import lean

REVISIONS = {
    "hhem": "vectara/hallucination_evaluation_model",
    "lettucedetect": "KRLabsOrg/lettucedect-base-modernbert-en-v1",
    "alignscore": "yzha/AlignScore",
    "minilm": "sentence-transformers/all-MiniLM-L6-v2",
}
PINNED = {
    "lettucedetect": "bbd77832f52f9bd87546a3924c032467921f5c34",
    "alignscore": "8509e78d25bb914939fc585c626500c9b2944249",
    "minilm": "1110a243fdf4706b3f48f1d95db1a4f5529b4d41",
}


ITEMS_FILE = "CAPEVAL_ITEMS_FILE"


def progress(stage: str, done: int, total: int) -> None:
    path = os.environ.get(ITEMS_FILE)
    if path:
        Path(path).write_text(f"{stage}:{done}/{total}", encoding="utf-8")


def counted(check: Any, total: int) -> Any:
    done = 0

    def call(*args: Any) -> Any:
        nonlocal done
        found = check(*args)
        done += 1
        progress("items", done, total)
        return found

    return call


def versions(names: list[str]) -> dict[str, str]:
    out = {}
    for name in names:
        try:
            out[name] = metadata.version(name)
        except metadata.PackageNotFoundError:
            out[name] = "not installed"
    return out


def labels(request: dict[str, Any]) -> dict[str, Any]:
    import numpy
    import pandas
    from crowdkit.aggregation import GLAD, MACE, DawidSkene, MajorityVote, Wawa

    frame = pandas.DataFrame(request["votes"], columns=["task", "worker", "label"])
    out = {}
    makers: dict[str, Any] = {
        "majority": lambda: MajorityVote(),
        "wawa": lambda: Wawa(),
        "dawid_skene": lambda: DawidSkene(n_iter=100),
        "glad": lambda: GLAD(n_iter=100, silent=True),
        "mace": lambda: MACE(n_restarts=10, n_iter=50, random_state=0),
    }
    for name in request.get("methods", list(makers)):
        numpy.random.seed(0)
        random.seed(0)
        model = makers[name]()
        fit = getattr(model, "fit_predict_proba", None)
        table = fit(frame)
        positive = table[1] if 1 in table.columns else table.iloc[:, -1] * 0.0
        out[name] = {str(task): float(value) for task, value in positive.items()}
    return {"posteriors": out, "versions": versions(["crowd-kit"])}


def labels_batch(request: dict[str, Any]) -> dict[str, Any]:
    workers = max(1, min(int(request.get("workers", 1)), os.cpu_count() or 1))
    if workers == 1:
        return {"replies": [labels(part) for part in request["requests"]]}
    with ProcessPoolExecutor(workers) as pool:
        return {"replies": list(pool.map(labels, request["requests"]))}


def calibrators(request: dict[str, Any]) -> dict[str, Any]:
    results = [calibrate_one(call) for call in request["calls"]]
    return {"results": results, "versions": versions(["mapie", "scikit-learn", "venn-abers"])}


def calibrate_one(request: dict[str, Any]) -> dict[str, Any]:
    import numpy
    from sklearn.isotonic import IsotonicRegression
    from sklearn.linear_model import LogisticRegression

    scores = numpy.array(request["scores"], dtype=float)
    truth = numpy.array(request["labels"], dtype=int)
    grid = numpy.array(request["grid"], dtype=float)
    out: dict[str, Any] = {"probabilities": {}, "mapie": None}
    if len(set(truth.tolist())) == 2:
        platt = LogisticRegression(C=1e6).fit(scores[:, None], truth)
        out["probabilities"]["platt"] = platt.predict_proba(grid[:, None])[:, 1].tolist()
        isotonic = IsotonicRegression(out_of_bounds="clip", y_min=0.0, y_max=1.0).fit(scores, truth)
        out["probabilities"]["isotonic"] = isotonic.predict(grid).tolist()
        try:
            from venn_abers import VennAbers

            calibrator = VennAbers()
            stacked = numpy.column_stack([1 - scores, scores])
            calibrator.fit(stacked, truth)
            probabilities, _ = calibrator.predict_proba(numpy.column_stack([1 - grid, grid]))
            out["probabilities"]["venn_abers"] = probabilities[:, 1].tolist()
        except ImportError:
            out["venn_abers_error"] = "venn-abers is not installed"
    out["mapie"] = mapie_cut(scores, truth, grid, request["alpha"], request["delta"])
    return out


def mapie_cut(scores: Any, truth: Any, grid: Any, alpha: float, delta: float) -> float | None:
    import numpy
    from mapie.risk_control import BinaryClassificationController

    if len(truth) == 0:
        return None

    def predict(values: Any) -> Any:
        column = numpy.asarray(values, dtype=float)[:, 0]
        return numpy.column_stack([1 - column, column])

    controller = BinaryClassificationController(
        predict_function=predict,
        risk="precision",
        target_level=1 - alpha,
        confidence_level=1 - delta,
        best_predict_param_choice="recall",
        list_predict_params=grid,
    )
    try:
        controller.calibrate(scores[:, None], truth)
    except ValueError:
        return None
    best = controller.best_predict_param
    return None if best is None else float(best)


def cbpe(request: dict[str, Any]) -> dict[str, Any]:
    return {"runs": [cbpe_one(run, request["chunk"]) for run in request["runs"]], "versions": versions(["nannyml"])}


def cbpe_one(request: dict[str, Any], chunk: int) -> list[int] | dict[str, str]:
    try:
        return cbpe_fit(request, chunk)
    except ValueError as error:
        return {"error": str(error)}


def cbpe_fit(request: dict[str, Any], chunk: int) -> list[int]:
    import nannyml
    import pandas

    reference = pandas.DataFrame(request["reference"])
    analysis = pandas.DataFrame(request["analysis"])
    estimator = nannyml.CBPE(
        metrics=["accuracy"],
        y_pred_proba="score",
        y_pred="pred",
        y_true="label",
        problem_type="classification_binary",
        chunk_size=chunk,
    )
    estimator.fit(reference)
    found = estimator.estimate(analysis).filter(period="analysis").to_df()
    alerts = found[("accuracy", "alert")].tolist()
    return [min((i + 1) * chunk, len(analysis)) - 1 for i, alert in enumerate(alerts) if alert]


def minilm(directory: Path) -> tuple[str, str]:
    from huggingface_hub import hf_hub_download

    repo, revision = REVISIONS["minilm"], PINNED["minilm"]
    model = hf_hub_download(repo, "onnx/model.onnx", revision=revision, cache_dir=str(directory))
    return model, hf_hub_download(repo, "tokenizer.json", revision=revision, cache_dir=str(directory))


def embedder(directory: Path) -> Any:
    import numpy
    import onnxruntime
    from tokenizers import Tokenizer

    model, vocabulary = minilm(directory)
    tokenizer = Tokenizer.from_file(vocabulary)
    tokenizer.enable_truncation(256)
    session = onnxruntime.InferenceSession(model, providers=["CPUExecutionProvider"])
    wanted = {i.name for i in session.get_inputs()}

    seen: dict[str, Any] = {}

    def embed(text: str) -> Any:
        if text not in seen:
            seen[text] = vector(text)
        return seen[text]

    def vector(text: str) -> Any:
        encoded = tokenizer.encode(text)
        feeds = {
            "input_ids": numpy.array([encoded.ids], dtype=numpy.int64),
            "attention_mask": numpy.array([encoded.attention_mask], dtype=numpy.int64),
            "token_type_ids": numpy.array([encoded.type_ids], dtype=numpy.int64),
        }
        hidden = session.run(None, {k: v for k, v in feeds.items() if k in wanted})[0][0]
        mask = feeds["attention_mask"][0][:, None]
        pooled = (hidden * mask).sum(0) / mask.sum()
        return pooled / numpy.linalg.norm(pooled)

    return embed


class Cache:
    def __init__(self, key: str, threshold: float | None, embed: Any, directory: Path) -> None:
        from gptcache import Cache as Gpt
        from gptcache.adapter.api import get, put
        from gptcache.manager import CacheBase, VectorBase, get_data_manager
        from gptcache.processor.pre import get_prompt
        from gptcache.similarity_evaluation.distance import SearchDistanceEvaluation

        self.key = key
        self.threshold = threshold
        self.embed = embed
        self.get_fn, self.put_fn = get, put
        self.store: dict[str, int] = {}
        self.vectors: list[tuple[Any, int]] = []
        self.cache = Gpt()
        if threshold is None:
            manager = get_data_manager(data_path=str(directory / f"{key}.map"))
            self.cache.init(pre_embedding_func=get_prompt, data_manager=manager)
        else:
            manager = get_data_manager(
                CacheBase("sqlite", sql_url=f"sqlite:///{(directory / f'{key}-{threshold}.db').as_posix()}"),
                VectorBase("faiss", dimension=384, index_path=str(directory / f"{key}-{threshold}.faiss")),
            )
            self.cache.init(
                pre_embedding_func=get_prompt,
                embedding_func=lambda text, **_: embed(text).astype("float32"),
                data_manager=manager,
                similarity_evaluation=SearchDistanceEvaluation(),
            )
            self.cache.config.similarity_threshold = threshold

    def text(self, event: dict[str, Any]) -> str:
        return event["claim"] if self.key == "claim" else f"{event['claim']}\n{event['evidence']}"

    def get(self, event: dict[str, Any]) -> int | None:
        found = self.get_fn(self.text(event), cache_obj=self.cache)
        return None if found is None else int(found)

    def put(self, event: dict[str, Any], label: int) -> None:
        self.put_fn(self.text(event), str(label), cache_obj=self.cache)


def memory(request: dict[str, Any]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        return replay(request, Path(directory))


MEMORY_STATE: dict[str, Any] = {}


def memory_start(directory: str) -> None:
    MEMORY_STATE["directory"] = Path(directory)
    MEMORY_STATE["embed"] = None


def memory_embedding() -> Any:
    if MEMORY_STATE["embed"] is None:
        MEMORY_STATE["embed"] = embedder(MEMORY_STATE["directory"])
    return MEMORY_STATE["embed"]


def memory_part(numbered: tuple[int, dict[str, Any]]) -> dict[str, Any]:
    n, part = numbered
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        return replay(part, Path(directory) / str(n), memory_embedding)


def memory_batch(request: dict[str, Any]) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        cache = str(request.get("cache") or Path(directory) / "model")
        if any("similar" in arm for part in request["requests"] for arm in part.get("arms", ["similar"])):
            minilm(Path(cache))
        parts = list(enumerate(request["requests"]))
        workers = max(1, min(int(request.get("workers", 1)), os.cpu_count() or 1, len(parts)))
        if workers == 1:
            memory_start(cache)
            return {"replies": [memory_part(numbered) for numbered in parts]}
        with ProcessPoolExecutor(workers, initializer=memory_start, initargs=(cache,)) as pool:
            return {"replies": list(pool.map(memory_part, parts))}


def replay(request: dict[str, Any], work: Path, embedding: Any = None) -> dict[str, Any]:
    arms: dict[str, tuple[str, float | None]] = {
        "exact_claim": ("claim", None),
        "exact_claim_evidence": ("claim_evidence", None),
        "similar_0.8": ("claim", 0.8),
        "similar_0.9": ("claim", 0.9),
    }
    out: dict[str, Any] = {}
    embed = None
    for name in request.get("arms", list(arms)):
        key, threshold = arms[name]
        if threshold is not None and embed is None:
            embed = embedding() if embedding is not None else embedder(work)
        directory = work / name
        directory.mkdir(parents=True, exist_ok=True)
        cache = Cache(key, threshold, embed, directory)
        answers = []
        for event in request["events"]:
            if event["op"] == "get":
                answers.append(cache.get(event))
            else:
                cache.put(event, int(event["label"]))
        out[name] = answers
    return {"answers": out, "versions": versions(["gptcache", "onnxruntime", "faiss-cpu"])}


def ranker(request: dict[str, Any]) -> dict[str, Any]:
    import lightgbm
    import numpy

    train = request["train"]
    with_position = request["position"]
    columns = len(train[0]["features"][0]) if train else 0
    positions = []
    if with_position:
        positions = [p for q in train for p in q["positions"]]
    x = numpy.array([row for q in train for row in q["features"]], dtype=float).reshape(-1, columns or 1)
    y = numpy.array([v for q in train for v in q["relevance"]], dtype=int)
    group = [len(q["features"]) for q in train]
    out = []
    for params in request["grid"]:
        data = lightgbm.Dataset(x, y, group=group, position=positions if with_position else None)
        booster = (
            lightgbm.train(
                {
                    "objective": "lambdarank",
                    "learning_rate": params["learning_rate"],
                    "num_leaves": params["leaves"],
                    "min_data_in_leaf": 1,
                    "deterministic": True,
                    "seed": 0,
                    "num_threads": 1,
                    "verbosity": -1,
                },
                data,
                num_boost_round=params["rounds"],
            )
            if params["rounds"] > 0 and group
            else None
        )
        rankings = []
        for q in request["rank"]:
            features = numpy.array(q, dtype=float)
            scores = numpy.zeros(len(features)) if booster is None else booster.predict(features)
            rankings.append(sorted(range(len(features)), key=lambda i: (-scores[i], i)))
        out.append(rankings)
    return {"rankings": out, "versions": versions(["lightgbm"])}


def devtext(request: dict[str, Any]) -> dict[str, Any]:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "aggrefact"))
    import os

    import run

    out = {}
    for subset, indexes in request["subsets"].items():
        rows = run.load_subset(subset, "dev", os.environ.get("HF_TOKEN"))
        out[subset] = {str(i): {"doc": rows[i]["doc"], "claim": rows[i]["claim"]} for i in indexes}
    return {"rows": out, "dataset": run.DATASET}


def redact(request: dict[str, Any]) -> dict[str, Any]:
    from presidio_analyzer import AnalyzerEngine
    from presidio_analyzer.nlp_engine import NlpEngineProvider
    from presidio_anonymizer import AnonymizerEngine

    provider = NlpEngineProvider(
        nlp_configuration={"nlp_engine_name": "spacy", "models": [{"lang_code": "en", "model_name": "en_core_web_sm"}]}
    )
    analyzer = AnalyzerEngine(nlp_engine=provider.create_engine(), supported_languages=["en"])
    anonymizer = AnonymizerEngine()
    out = []
    for text in request["texts"]:
        found = analyzer.analyze(text=text, language="en")
        out.append(anonymizer.anonymize(text=text, analyzer_results=found).text)
    return {"texts": out, "versions": versions(["presidio-analyzer", "presidio-anonymizer", "spacy", "en_core_web_sm"])}


def optimise(request: dict[str, Any]) -> dict[str, Any]:
    import optuna

    optuna.logging.set_verbosity(optuna.logging.ERROR)
    space = request["space"]
    samplers = {"tpe": "TPESampler", "random": "RandomSampler", "gp": "GPSampler"}
    sampler_class = getattr(optuna.samplers, samplers[request["sampler"]])
    study = optuna.create_study(direction="minimize", sampler=sampler_class(seed=request["seed"]))
    study.enqueue_trial(request["start"])
    for _ in range(request["trials"]):
        trial = study.ask()
        if request.get("indexed"):
            knobs = {name: trial.suggest_int(name, 0, len(values) - 1) for name, values in sorted(space.items())}
        else:
            knobs = {name: trial.suggest_categorical(name, values) for name, values in sorted(space.items())}
        print(json.dumps({"knobs": knobs}), flush=True)
        study.tell(trial, float(json.loads(sys.stdin.readline())["value"]))
    return {"best": study.best_params, "versions": versions(["optuna"])}


def drift_detect(request: dict[str, Any]) -> dict[str, Any]:
    from frouros.detectors import concept_drift as library

    names = {"cusum": "CUSUM", "page_hinkley": "PageHinkley", "ddm": "DDM", "adwin": "ADWIN"}
    detector_class = getattr(library, names[request["detector"]])
    config_class = getattr(library, names[request["detector"]] + "Config")
    alarms = []
    for setting in request["settings"]:
        row = []
        for stream in request["streams"]:
            detector = detector_class(config=config_class(**setting))
            first = -1
            for index, outcome in enumerate(stream):
                detector.update(value=int(outcome))
                if detector.status["drift"]:
                    first = index
                    break
            row.append(first)
        alarms.append(row)
    return {"alarms": alarms, "versions": versions(["frouros"])}


def checker(request: dict[str, Any]) -> dict[str, Any]:
    system = request["system"]
    rows = request["rows"]
    if system in ("hhem", "minicheck-roberta", "minicheck-flan-t5"):
        sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "aggrefact"))
        import run

        built = run.build([system])[system]
        if system == "hhem":
            lean.blockwise_attention(built.model.t5.transformer.encoder)
        check = counted(built.check, len(rows))
        found = [check(r["doc"], r["claim"]) for r in rows]
        return {"preds": [v.pred for v in found], "scores": [v.score for v in found], "meta": built.meta}
    if system == "lettucedetect":
        from huggingface_hub import snapshot_download
        from lettucedetect.models.inference import HallucinationDetector

        path = snapshot_download(REVISIONS[system], revision=PINNED[system])
        detector = HallucinationDetector(method="transformer", model_path=path)
        spans = counted(
            lambda r: detector.predict(context=[r["doc"]], answer=r["claim"], output_format="spans"), len(rows)
        )
        preds = [int(not spans(r)) for r in rows]
        meta = {"revision": PINNED[system], "license": "MIT", **versions(["lettucedetect"])}
        return {"preds": preds, "scores": [float(p) for p in preds], "meta": meta}
    if system == "alignscore":
        from alignscore import AlignScore
        from huggingface_hub import hf_hub_download

        weights = hf_hub_download(REVISIONS[system], "AlignScore-base.ckpt", revision=PINNED[system])
        scorer = AlignScore(
            model="roberta-base", batch_size=4, device="cpu", ckpt_path=weights, evaluation_mode="nli_sp"
        )
        if os.environ.get(ITEMS_FILE):
            scorer.model.inference_per_example = counted(scorer.model.inference_per_example, len(rows))
        scores = [float(s) for s in scorer.score(contexts=[r["doc"] for r in rows], claims=[r["claim"] for r in rows])]
        meta = {"revision": PINNED[system], "license": "MIT", **versions(["alignscore"])}
        return {"preds": [int(s >= 0.5) for s in scores], "scores": scores, "meta": meta}
    raise ValueError(f"unknown checker {system}")


def step_callbacks() -> list[Any] | None:
    if not os.environ.get(ITEMS_FILE):
        return None
    from transformers import TrainerCallback

    class Steps(TrainerCallback):
        def on_step_end(self, args: Any, state: Any, control: Any, **_: Any) -> None:
            progress("steps", state.global_step, state.max_steps)

    return [Steps()]


def setfit(train: list[dict[str, Any]], iterations: int, seed: int, wrap: Any = lambda trainer: trainer) -> Any:
    from datasets import Dataset
    from setfit import SetFitModel, Trainer, TrainingArguments

    repo, revision = REVISIONS["minilm"], PINNED["minilm"]
    model = SetFitModel.from_pretrained(repo, revision=revision)
    data = Dataset.from_dict(
        {
            "text": [f"{r['premise']} [SEP] {r['claim']}" for r in train],
            "label": [int(r["label"] > 0.5) for r in train],
        }
    )
    arguments = TrainingArguments(num_epochs=1, batch_size=16, num_iterations=iterations, seed=seed)
    wrap(Trainer)(model=model, args=arguments, train_dataset=data, callbacks=step_callbacks()).train()
    return model


def finetune(request: dict[str, Any]) -> dict[str, Any]:
    method = request["method"]
    train, rows = request["train"], request["eval"]
    seed = request.get("seed", 0)
    random.seed(seed)
    if method == "setfit":
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            model = setfit(train, request.get("iterations", 20), seed, partial(lean.streamed, folder=folder))
        preds = [int(p) for p in model.predict([f"{r['premise']} [SEP] {r['claim']}" for r in rows])]
        return {"preds": preds, "meta": versions(["setfit", "sentence-transformers", "transformers", "torch"])}
    if method == "lora":
        return plain_lora(request)
    raise ValueError(f"unknown method {method}")


def plain_lora(request: dict[str, Any]) -> dict[str, Any]:
    import torch
    from peft import LoraConfig, TaskType, get_peft_model
    from transformers import AutoModelForSequenceClassification, AutoTokenizer

    seed = request.get("seed", 0)
    torch.manual_seed(seed)
    base = request["base"]
    tokenizer = AutoTokenizer.from_pretrained(base)
    model = AutoModelForSequenceClassification.from_pretrained(base)
    names = {str(v).lower(): int(k) for k, v in model.config.id2label.items()}
    positive = names["entailment"]
    model = get_peft_model(model, LoraConfig(task_type=TaskType.SEQ_CLS, r=8, lora_alpha=16, lora_dropout=0.0))

    def encode(part: list[dict[str, Any]]) -> Any:
        return tokenizer(
            [r["premise"] for r in part],
            [r["claim"] for r in part],
            truncation="only_first",
            max_length=request.get("max_tokens", 256),
            padding=True,
            return_tensors="pt",
        )

    optimiser = torch.optim.AdamW([p for p in model.parameters() if p.requires_grad], lr=2e-4)
    order = list(range(len(request["train"])))
    batch = 8
    model.train()
    for _ in range(request.get("epochs", 3)):
        random.shuffle(order)
        for start in range(0, len(order), batch):
            part = [request["train"][i] for i in order[start : start + batch]]
            logits = model(**encode(part)).logits
            others = [i for i in range(logits.shape[1]) if i != positive]
            margin = logits[:, positive] - torch.logsumexp(logits[:, others], dim=1)
            target = torch.tensor([float(r["label"] > 0.5) for r in part])
            loss = torch.nn.functional.binary_cross_entropy_with_logits(margin, target)
            loss.backward()
            optimiser.step()
            optimiser.zero_grad()
    model.eval()
    preds = []
    with torch.inference_mode():
        for start in range(0, len(request["eval"]), batch):
            logits = model(**encode(request["eval"][start : start + batch])).logits
            preds.extend(int(i == positive) for i in logits.argmax(1).tolist())
    return {"preds": preds, "meta": versions(["peft", "transformers", "torch"])}


TASKS = {
    "devtext": devtext,
    "labels": labels,
    "labels_batch": labels_batch,
    "calibrators": calibrators,
    "cbpe": cbpe,
    "memory": memory,
    "memory_batch": memory_batch,
    "ranker": ranker,
    "redact": redact,
    "optimise": optimise,
    "drift_detect": drift_detect,
    "checker": checker,
    "finetune": finetune,
}


def main() -> None:
    task, source, target = sys.argv[1:4]
    request = json.loads(Path(source).read_text(encoding="utf-8"))
    result = TASKS[task](request)
    Path(target).write_text(json.dumps(result), encoding="utf-8")


if __name__ == "__main__":
    main()
