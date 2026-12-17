import difflib
import importlib
import importlib.util
import re
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, compare, reviewer, rivals, stats
from lumen_lab.capeval.server import lumen_server

SENTENCES = 1000
PER_SERVER = 400
TYPES = ("name", "email", "phone", "address", "iban", "dob")
TOKEN = re.compile(r"\w+|\W+")
TEMPLATES = (
    "{name} signed the form.",
    "The invoice was sent to {email} on Monday.",
    "Please call {phone} before noon.",
    "The parcel goes to {address} next week.",
    "Payment arrived from account {iban} yesterday.",
    "The record lists {dob} as the date of birth.",
    "{name} can be reached at {email} for questions.",
    "{name} can be reached at {phone} after work.",
    "Send the contract for {name} to {address} today.",
    "The refund for {name} went to {iban} last Friday.",
    "{name} was born on {dob} according to the file.",
    "Write to {email} or call {phone} about the order.",
    "The tenant at {address} is {name} since spring.",
    "Our contact for billing is {name} at {email} now.",
    "The courier rang {phone} from {address} twice.",
    "Transfer the deposit to {iban} held by {name} soon.",
    "The patient born on {dob} left {phone} as a contact.",
    "A reply from {email} confirmed the booking for {name}.",
    "The warranty card names {name} of {address} as owner.",
    "Payroll for {name} uses the account {iban} this year.",
    "The support ticket was opened by {email} last night.",
    "The visitor badge shows {name} and the date {dob} clearly.",
    "Deliveries to {address} need a signature from {name} first.",
    "The bank flagged {iban} after a call from {phone} today.",
    "{name} moved to {address} in the autumn.",
    "Membership for {name}, born {dob}, renews in June.",
    "The newsletter bounced for {email} three times.",
    "Ask {name} to confirm the number {phone} by email.",
    "The lease for {address} was mailed to {email} already.",
    "The claim form of {name} quotes account {iban} twice.",
    "Meeting notes went to {email} and to {name} directly.",
    "The clinic has {dob} and {address} on record.",
    "{name} asked us to remove {email} from the list.",
    "The new hire {name} gave {phone} as an emergency line.",
    "Statements for {iban} are posted to {address} monthly.",
    "The library card of {name} expires after the date {dob} passes.",
    "Reset links are sent to {email} or texted to {phone} only.",
    "The survey was completed by {name} from {address} online.",
    "The order by {name} was paid from {iban} in full.",
    "The school office holds {dob} and {phone} for the pupil.",
)


@dataclass(frozen=True)
class Sentence:
    text: str
    entities: tuple[tuple[str, int, int], ...]


def generate(count: int, seed: int = 0) -> list[Sentence]:
    Faker = importlib.import_module("faker").Faker
    Faker.seed(seed)
    fake = Faker("en_US")
    makers = {
        "name": fake.name,
        "email": fake.email,
        "phone": fake.phone_number,
        "address": lambda: fake.address().replace("\n", ", "),
        "iban": fake.iban,
        "dob": lambda: fake.date_of_birth().isoformat(),
    }
    out = []
    for n in range(count):
        parts = re.split(r"\{(\w+)\}", TEMPLATES[n % len(TEMPLATES)])
        text = parts[0]
        entities = []
        for kind, tail in zip(parts[1::2], parts[2::2], strict=True):
            value = makers[kind]()
            entities.append((kind, len(text), len(text) + len(value)))
            text += value + tail
        out.append(Sentence(text, tuple(entities)))
    return out


def kept_positions(original: str, redacted: str) -> set[int]:
    before = TOKEN.findall(original)
    after = TOKEN.findall(redacted)
    starts = [0]
    for token in before:
        starts.append(starts[-1] + len(token))
    matcher = difflib.SequenceMatcher(a=before, b=after, autojunk=False)
    kept: set[int] = set()
    for block in matcher.get_matching_blocks():
        for i in range(block.a, block.a + block.size):
            if before[i][0].isalnum():
                kept.update(range(starts[i], starts[i + 1]))
    return kept


def entities_in(claim: str, sentence: Sentence) -> list[tuple[str, int, int]]:
    offset = sentence.text.find(claim[:-1] if claim.endswith(".") else claim)
    if offset < 0:
        return []
    out = []
    for kind, start, end in sentence.entities:
        low, high = max(0, start - offset), min(len(claim), end - offset)
        if low < high:
            out.append((kind, low, high))
    return out


def scored(
    claim: str, redacted: str, entities: Sequence[tuple[str, int, int]]
) -> tuple[list[tuple[str, int]], int, int]:
    kept = kept_positions(claim, redacted)
    found = []
    for kind, start, end in entities:
        leaked = any(i in kept for i in range(start, end) if claim[i].isalnum())
        found.append((kind, int(not leaked)))
    inside = {i for _, start, end in entities for i in range(start, end)}
    removed = [i for i, ch in enumerate(claim) if ch.isalnum() and i not in kept]
    return found, sum(i in inside for i in removed), len(removed)


def lumen_redact(
    binary: str, sentences: Sequence[Sentence], provenance: common.Provenance | None = None
) -> list[tuple[Sentence, str, str]]:
    env = {
        "LUMEN_AUDIT_P": "1",
        "LUMEN_REVIEW_CONTROL_SHARE": "0",
        "LUMEN_REVIEW_DAILY_BUDGET": "1000",
    }
    out: list[tuple[Sentence, str, str]] = []
    for start in range(0, len(sentences), PER_SERVER):
        part = sentences[start : start + PER_SERVER]
        if provenance is not None:
            provenance.tick(len(part))
        with lumen_server(binary, env, ingest=False) as server:
            owner: dict[str, Sentence] = {}
            for sentence in part:
                reply = server.request(
                    "POST",
                    "/v1/verify",
                    {
                        "format": "lumen-verify/0.1",
                        "answer": sentence.text,
                        "passages": [{"id": "p", "text": sentence.text}],
                    },
                )
                assert reply is not None
                for (claim_id,) in server.rows("SELECT id FROM claims"):
                    owner.setdefault(claim_id, sentence)
            while len(owner) > 0:
                item = reviewer.next_item(server)
                if item is None:
                    break
                server.request(
                    "POST",
                    f"/v1/review/{item['id']}/label",
                    {"label": "supported", "evidence_shown": "yes", "seconds": 1.0},
                )
                claim_id = server.rows("SELECT claim_id FROM review_items WHERE id = ?", (item["id"],))[0][0]
                if claim_id not in owner:
                    continue
                shown = server.request("POST", f"/v1/claims/{claim_id}/share", {"redact": []})
                raw = server.rows("SELECT claim_text FROM claims WHERE id = ?", (claim_id,))[0][0]
                out.append((owner[claim_id], raw, shown["claim"]))
    return out


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("redaction", (), smoke)
    rival = rival or rivals.Rival("classic")
    if importlib.util.find_spec("faker") is None:
        result = compare.blocked("H-H", "install", "faker is not installed for the harness interpreter")
        return compare.write(out, "redaction", [result], provenance)
    sentences = generate(20 if smoke else SENTENCES)
    provenance.stage("lumen", len(sentences))
    rows = lumen_redact(binary, sentences, provenance)
    entities = [entities_in(raw, sentence) for sentence, raw, _ in rows]

    def arm(texts: Sequence[str]) -> tuple[dict[str, list[int]], float | None]:
        by_type: dict[str, list[int]] = {t: [] for t in TYPES}
        inside = removed = 0
        for (_, raw, _), planted, redacted in zip(rows, entities, texts, strict=True):
            found, good, total = scored(raw, redacted, planted)
            inside += good
            removed += total
            for kind, hit in found:
                by_type[kind].append(hit)
        return by_type, inside / removed if removed else None

    lumen, lumen_precision = arm([redacted for _, _, redacted in rows])
    flat = [v for t in TYPES for v in lumen[t]]
    secondary: dict[str, Any] = {
        "claims": len(rows),
        "entities": len(flat),
        "lumen": {"precision": lumen_precision, "recall": {t: share(lumen[t]) for t in TYPES}},
    }
    provenance.stage("presidio", len(rows))
    try:
        reply = rival("redact", {"texts": [raw for _, raw, _ in rows]})
    except rivals.NotRun as error:
        entries = [rivals.not_run("presidio", error)]
    else:
        theirs, precision = arm(reply["texts"])
        secondary["presidio"] = {"precision": precision, "recall": {t: share(theirs[t]) for t in TYPES}}
        entries = [
            {
                "name": "presidio",
                "status": "ok",
                "value": stats.mean([v for t in TYPES for v in theirs[t]]),
                "safe": True,
                "units": theirs,
                "versions": reply["versions"],
            }
        ]

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return {t: list(zip(lumen[t], best["units"][t], strict=True)) for t in TYPES if lumen[t]}

    result = compare.comparison(
        "H-H",
        "entity-level recall",
        0.02,
        True,
        {"value": stats.mean(flat), "safe": True},
        entries,
        strata,
        secondary=secondary,
        notes=["Both arms redact the same claim texts, as Lumen's sentence splitter produced them."],
    )
    return compare.write(out, "redaction", [result], provenance)


def share(values: Sequence[int]) -> float | None:
    return sum(values) / len(values) if values else None
