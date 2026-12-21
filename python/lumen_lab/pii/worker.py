import argparse
import hashlib
import importlib
import json
import re
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

FLOOR = 0.05
Found = tuple[int, int, float, str]
Predict = Callable[[str], list[Found]]

URCHADE = (
    "person",
    "organization",
    "phone number",
    "address",
    "passport number",
    "email",
    "credit card number",
    "social security number",
    "health insurance id number",
    "date of birth",
    "mobile phone number",
    "bank account number",
    "medication",
    "cpf",
    "driver's license number",
    "tax identification number",
    "medical condition",
    "identity card number",
    "national id number",
    "ip address",
    "email address",
    "iban",
    "credit card expiration date",
    "username",
    "health insurance number",
    "registration number",
    "student id number",
    "insurance number",
    "flight number",
    "landline phone number",
    "blood type",
    "cvv",
    "reservation number",
    "digital signature",
    "social media handle",
    "license plate number",
    "cnpj",
    "postal code",
    "serial number",
    "vehicle registration number",
    "credit card brand",
    "fax number",
    "visa number",
    "insurance company",
    "identity document number",
    "transaction number",
    "national health insurance number",
    "cvc",
    "birth certificate number",
    "train ticket number",
    "passport expiration date",
)
KNOWLEDGATOR = (
    "name",
    "first name",
    "last name",
    "name medical professional",
    "dob",
    "age",
    "gender",
    "marital status",
    "email address",
    "phone number",
    "ip address",
    "url",
    "location address",
    "location street",
    "location city",
    "location state",
    "location country",
    "location zip",
    "account number",
    "bank account",
    "routing number",
    "credit card",
    "credit card expiration",
    "cvv",
    "ssn",
    "money",
    "condition",
    "medical process",
    "drug",
    "dose",
    "blood type",
    "injury",
    "organization medical facility",
    "healthcare number",
    "medical code",
    "passport number",
    "driver license",
    "username",
    "password",
    "vehicle id",
)
FASTINO = (
    "person",
    "full_name",
    "first_name",
    "middle_name",
    "last_name",
    "date_of_birth",
    "email",
    "phone_number",
    "address",
    "street_address",
    "city",
    "state_or_region",
    "postal_code",
    "country",
    "government_id",
    "national_id_number",
    "passport_number",
    "drivers_license_number",
    "license_number",
    "tax_id",
    "tax_number",
    "bank_account",
    "account_number",
    "routing_number",
    "iban",
    "payment_card",
    "card_number",
    "card_expiry",
    "card_cvv",
    "username",
    "ip_address",
    "account_id",
    "sensitive_account_id",
    "password",
    "secret",
    "api_key",
    "access_token",
    "recovery_code",
    "sensitive_date",
    "document_date",
    "expiration_date",
    "transaction_date",
)
NVIDIA = (
    "medical_record_number",
    "date_of_birth",
    "ssn",
    "date",
    "first_name",
    "email",
    "last_name",
    "customer_id",
    "employee_id",
    "name",
    "street_address",
    "phone_number",
    "ipv4",
    "credit_card_number",
    "license_plate",
    "address",
    "user_name",
    "device_identifier",
    "bank_routing_number",
    "date_time",
    "company_name",
    "unique_identifier",
    "biometric_identifier",
    "account_number",
    "city",
    "certificate_license_number",
    "time",
    "postcode",
    "vehicle_identifier",
    "coordinate",
    "country",
    "api_key",
    "ipv6",
    "password",
    "health_plan_beneficiary_number",
    "national_id",
    "tax_id",
    "url",
    "state",
    "swift_bic",
    "cvv",
    "pin",
)

SYSTEMS: dict[str, dict[str, Any]] = {
    "presidio-lg": {"family": "presidio", "spacy": "en_core_web_lg"},
    "presidio-sm": {"family": "presidio", "spacy": "en_core_web_sm"},
    "gliner-multi-pii": {
        "family": "gliner",
        "repo": "urchade/gliner_multi_pii-v1",
        "revision": "1fcf13e85f4eef5394e1fcd406cf2ca9ea82351d",
        "labels": URCHADE,
    },
    "gliner-pii-edge": {
        "family": "gliner",
        "repo": "knowledgator/gliner-pii-edge-v1.0",
        "revision": "9b7f39b0a2da971a5beea78d35f1539d4009c891",
        "labels": KNOWLEDGATOR,
    },
    "gliner-pii-base": {
        "family": "gliner",
        "repo": "knowledgator/gliner-pii-base-v1.0",
        "revision": "61726e0ad791dcab3e29339bbec3ad42ded65641",
        "labels": KNOWLEDGATOR,
    },
    "gliner2-fastino": {
        "family": "gliner2",
        "repo": "fastino/gliner2-privacy-filter-PII-multi",
        "revision": "bb79244e189b0b5ae62b0abe00922b5931800864",
        "labels": FASTINO,
    },
    "nvidia-gliner-pii": {
        "family": "gliner",
        "repo": "nvidia/gliner-PII",
        "revision": "bd23e8ef4425fd04e34c5204ab49ffaa706eae79",
        "labels": NVIDIA,
    },
    "openai-privacy-filter": {
        "family": "transformers",
        "repo": "openai/privacy-filter",
        "revision": "7ffa9a043d54d1be65afb281eddf0ffbe629385b",
    },
    "openmed-pii-small": {
        "family": "transformers",
        "repo": "OpenMed/OpenMed-PII-SuperClinical-Small-44M-v1",
        "revision": "a2360d3f42526fc660ac3b2b2301e1c2d94eba61",
    },
}


def windows(text: str, words: int = 120, overlap: int = 30) -> list[tuple[int, str]]:
    spans = [m.span() for m in re.finditer(r"\S+", text)]
    out = []
    for first in range(0, max(len(spans), 1), words - overlap):
        part = spans[first : first + words]
        if not part:
            break
        out.append((part[0][0], text[part[0][0] : part[-1][1]]))
        if first + words >= len(spans):
            break
    return out


def chunked(one: Predict) -> Predict:
    def run(text: str) -> list[Found]:
        found = {
            (start + offset, end + offset, score, label)
            for offset, chunk in windows(text)
            for start, end, score, label in one(chunk)
        }
        return sorted(found)

    return run


def size_mb(root: Path, suffixes: tuple[str, ...] = ()) -> float:
    files = [f for f in root.rglob("*") if f.is_file() and (not suffixes or f.suffix in suffixes)]
    return float(sum(f.stat().st_size for f in files)) / 1e6


def patient(fetch: Callable[[], str], attempts: int = 6) -> str:
    for attempt in range(attempts - 1):
        try:
            return fetch()
        except Exception as error:
            print(f"download attempt {attempt + 1} failed: {type(error).__name__}", flush=True)
            time.sleep(30 * 2**attempt)
    return fetch()


def snapshot(spec: dict[str, Any]) -> tuple[str, float]:
    hub = importlib.import_module("huggingface_hub")
    path = patient(
        lambda: str(
            hub.snapshot_download(
                spec["repo"],
                revision=spec["revision"],
                ignore_patterns=["onnx/*", "*.onnx", "*.onnx_data*", "original/*", "*.h5", "*.msgpack"],
            )
        )
    )
    return path, size_mb(Path(path), (".bin", ".safetensors", ".pt"))


def load(name: str) -> tuple[Predict, float | None]:
    spec = SYSTEMS[name]
    family = spec["family"]
    if family == "presidio":
        analyzer_module = importlib.import_module("presidio_analyzer")
        engines = importlib.import_module("presidio_analyzer.nlp_engine")
        engine = engines.NlpEngineProvider(
            nlp_configuration={
                "nlp_engine_name": "spacy",
                "models": [{"lang_code": "en", "model_name": spec["spacy"]}],
            }
        ).create_engine()
        analyzer = analyzer_module.AnalyzerEngine(nlp_engine=engine, supported_languages=["en"])
        model = importlib.import_module(spec["spacy"])
        size = size_mb(Path(str(model.__file__)).parent)

        def presidio(text: str) -> list[Found]:
            return [(r.start, r.end, float(r.score), r.entity_type) for r in analyzer.analyze(text=text, language="en")]

        return presidio, size
    path, size = snapshot(spec)
    if family == "gliner":
        gliner = importlib.import_module("gliner").GLiNER.from_pretrained(path)
        gliner.eval()

        def zero_shot(text: str) -> list[Found]:
            found = gliner.predict_entities(text, list(spec["labels"]), threshold=FLOOR)
            return [(e["start"], e["end"], float(e["score"]), e["label"]) for e in found]

        return chunked(zero_shot), size
    if family == "gliner2":
        second = importlib.import_module("gliner2").GLiNER2.from_pretrained(path)

        def schema(text: str) -> list[Found]:
            reply = second.extract_entities(
                text, list(spec["labels"]), threshold=FLOOR, include_confidence=True, include_spans=True
            )
            return [
                (e["start"], e["end"], float(e["confidence"]), label)
                for label, found in reply["entities"].items()
                for e in found
            ]

        return chunked(schema), size
    pipeline = importlib.import_module("transformers").pipeline(
        "token-classification", model=path, aggregation_strategy="simple"
    )

    def tagger(text: str) -> list[Found]:
        return [(int(e["start"]), int(e["end"]), float(e["score"]), e["entity_group"]) for e in pipeline(text)]

    return chunked(tagger), size


def peak_mb() -> float | None:
    try:
        resource = importlib.import_module("resource")
    except ImportError:
        return None
    return float(resource.getrusage(resource.RUSAGE_SELF).ru_maxrss) / 1024


def fingerprint(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:16]


def run(name: str, rows: list[dict[str, str]]) -> dict[str, Any]:
    predict, size = load(name)
    predict("Warm up with Jane Doe at jane@example.com.")
    docs = {}
    for row in rows:
        started = time.perf_counter()
        spans = predict(row["text"])
        ms = (time.perf_counter() - started) * 1000
        docs[row["id"]] = {"ms": ms, "spans": spans, "text": fingerprint(row["text"])}
    return {"system": name, "meta": {"model_mb": size, "peak_mb": peak_mb()}, "docs": docs}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("system", choices=sorted(SYSTEMS))
    parser.add_argument("--docs", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--shard", default="0/1")
    args = parser.parse_args()
    index, count = (int(n) for n in args.shard.split("/"))
    rows = [json.loads(line) for line in args.docs.read_text(encoding="utf-8").splitlines()][index::count]
    try:
        result = run(args.system, rows)
    except Exception as error:
        result = {"system": args.system, "not_run": f"{type(error).__name__}: {error}"[:600]}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result), encoding="utf-8")
    print(result.get("not_run", f"{args.system}: {len(rows)} documents"))


if __name__ == "__main__":
    main()
