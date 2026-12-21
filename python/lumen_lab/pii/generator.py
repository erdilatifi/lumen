import hashlib
import importlib
import random
import string
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab.pii.templates import BANKS, Bank

SPLITS = ("fit", "validation", "test")
KINDS = tuple(BANKS["fit"].carriers)
FORMS = ("normal", "odd", "partial", "misspelt", "unicode")
LAYOUTS = ("prose", "table", "form", "log", "long")
LOCALES = ("en_US", "en_GB", "de_DE", "fr_FR", "es_ES", "it_IT", "sq_AL")
FOREIGN = {"de": "de_DE", "fr": "fr_FR", "es": "es_ES", "it": "it_IT", "sq": "sq_AL"}
FOREIGN_EVERY = 10
VALIDATION_SEED = 20261221
FIT_SEED = 20261220
VALIDATION_DOCUMENTS = 1400
TEST_DOCUMENTS = 1400

AL_FIRST = (
    "Arben",
    "Besa",
    "Dritan",
    "Elira",
    "Fatjon",
    "Gentiana",
    "Ilir",
    "Jonida",
    "Kreshnik",
    "Luljeta",
    "Mirela",
    "Nertil",
    "Orjola",
    "Petrit",
    "Rudina",
    "Sokol",
    "Teuta",
    "Valbona",
    "Ylli",
    "Zana",
)
AL_LAST = (
    "Hoxha",
    "Shehu",
    "Leka",
    "Kola",
    "Dervishi",
    "Prifti",
    "Marku",
    "Gjoni",
    "Basha",
    "Meta",
    "Rama",
    "Berisha",
    "Krasniqi",
    "Gashi",
    "Deda",
    "Toska",
    "Murati",
    "Kurti",
    "Zeka",
    "Lleshi",
    "Spahiu",
    "Duka",
    "Frasheri",
    "Kadare",
    "Bardhi",
    "Cela",
    "Doda",
    "Elezi",
    "Fusha",
    "Hysa",
    "Ismaili",
    "Jaku",
    "Koci",
    "Lika",
    "Mema",
    "Nika",
    "Pango",
    "Qose",
    "Rexha",
    "Sula",
    "Tafa",
    "Ujkani",
    "Vata",
    "Xhafa",
    "Ymeri",
    "Zhupa",
    "Bregu",
    "Cami",
    "Dema",
    "Gega",
    "Haxhiu",
    "Kuka",
    "Laska",
    "Mucaj",
    "Ndreca",
)
AL_STREETS = (
    "Rruga e Durresit",
    "Rruga e Elbasanit",
    "Rruga Myslym Shyri",
    "Bulevardi Zogu I",
    "Rruga e Kavajes",
    "Rruga Sami Frasheri",
    "Rruga Ismail Qemali",
    "Rruga e Barrikadave",
    "Rruga Naim Frasheri",
    "Rruga Abdyl Frasheri",
    "Rruga e Dibres",
    "Rruga Fortuzi",
    "Rruga Bardhyl",
    "Rruga Siri Kodra",
    "Rruga Hoxha Tahsim",
    "Rruga Asim Vokshi",
    "Rruga Mihal Duri",
    "Rruga Luigj Gurakuqi",
    "Rruga Qemal Stafa",
    "Rruga Jordan Misja",
    "Rruga Frang Bardhi",
    "Rruga Reshit Collaku",
    "Rruga Brigada VIII",
    "Rruga Pjeter Budi",
)
AL_CITIES = ("Tirana", "Durres", "Shkoder", "Vlore", "Korce", "Elbasan", "Fier")
PRODUCTS = (
    "Aurora",
    "Nimbus",
    "Harbor",
    "Vertex",
    "Cobalt",
    "Marlin",
    "Juniper",
    "Orion",
    "Sable",
    "Tundra",
    "Kestrel",
    "Lumina",
    "Pioneer",
    "Quartz",
    "Ridge",
    "Summit",
    "Willow",
    "Zephyr",
    "Atlas",
    "Beacon",
    "Cinder",
    "Delta",
    "Ember",
    "Falcon",
)
TITLES = (
    "Emma",
    "The Great Gatsby",
    "Jane Eyre",
    "Don Quixote",
    "Anna Karenina",
    "David Copperfield",
    "Rebecca",
    "Oliver Twist",
    "Madame Bovary",
    "Robinson Crusoe",
    "Tom Jones",
    "Daniel Deronda",
    "Silas Marner",
    "Jude the Obscure",
    "Eugene Onegin",
    "Mrs Dalloway",
    "Adam Bede",
    "Lord Jim",
    "Ivanhoe",
    "Kidnapped",
    "Dracula",
    "Middlemarch",
    "Persuasion",
    "Villette",
)
TLDS = ("com", "net", "org", "de", "fr", "es", "it", "al", "co.uk", "io")


def bucket(value: str) -> int:
    return int.from_bytes(hashlib.sha256(value.casefold().encode()).digest()[:8], "big") % len(SPLITS)


def seed_from(path: Path) -> int:
    return int.from_bytes(hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).digest(), "big")


@dataclass(frozen=True)
class Entity:
    kind: str
    form: str
    start: int
    end: int
    subtype: str = ""


@dataclass(frozen=True)
class Document:
    id: str
    layout: str
    stratum: str
    text: str
    entities: tuple[Entity, ...]
    traps: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class Value:
    text: str
    subtype: str = ""


class Writer:
    def __init__(self) -> None:
        self.parts: list[str] = []
        self.length = 0
        self.entities: list[Entity] = []
        self.traps: list[tuple[int, int]] = []

    def add(self, text: str) -> None:
        self.parts.append(text)
        self.length += len(text)

    def fill(self, template: str, slots: list[tuple[str, str, Value]]) -> None:
        rest = template
        for name, form, value in slots:
            before, _, rest = rest.partition("{" + name + "}")
            self.add(before)
            self.entities.append(
                Entity(name_kind(name), form, self.length, self.length + len(value.text), value.subtype)
            )
            self.add(value.text)
        self.add(rest)


def name_kind(slot: str) -> str:
    return "name" if slot == "who" else slot


class Pools:
    def __init__(self, split: str, rng: random.Random) -> None:
        self.index = SPLITS.index(split)
        self.rng = rng
        factory = importlib.import_module("faker").Faker
        self.fakes: dict[str, Any] = {}
        self.surnames: dict[str, list[str]] = {}
        self.italian_cities = sorted(importlib.import_module("faker.providers.address.it_IT").Provider.cities)
        for locale in LOCALES:
            if locale == "sq_AL":
                self.surnames[locale] = self.own(AL_LAST)
                continue
            fake = factory(locale)
            fake.seed_instance(rng.getrandbits(64))
            self.fakes[locale] = fake
            provider = importlib.import_module(f"faker.providers.person.{locale}").Provider
            self.surnames[locale] = self.own(sorted(set(provider.last_names)))

    def own(self, values: Any) -> list[str]:
        return [v for v in values if bucket(v) == self.index]

    def draw(self, make: Callable[[], str]) -> str:
        for _ in range(1000):
            value = make()
            if bucket(value) == self.index:
                return value
        raise RuntimeError("no value in this split's pool after 1000 draws")

    def first(self, locale: str) -> str:
        if locale == "sq_AL":
            return self.rng.choice(AL_FIRST)
        return str(self.fakes[locale].first_name())

    def surname(self, locale: str) -> str:
        return self.rng.choice(self.surnames[locale])

    def street(self, locale: str) -> str:
        if locale == "sq_AL":
            return self.rng.choice(self.own(AL_STREETS))
        return self.draw(lambda: str(self.fakes[locale].street_name()))

    def domain(self) -> str:
        words = self.surnames["en_US"] + self.surnames["de_DE"]

        def make() -> str:
            stem = self.rng.choice(words).lower().replace(" ", "").replace("'", "")
            tail = self.rng.choice(("mail", "group", "works", "labs", "hq", "online", "post", "corp"))
            return f"{stem}-{tail}.{self.rng.choice(TLDS)}"

        return self.draw(make)

    def city(self, locale: str) -> str:
        if locale == "sq_AL":
            return self.rng.choice(AL_CITIES)
        if locale == "it_IT":
            return str(self.rng.choice(self.italian_cities))
        return str(self.fakes[locale].city())

    def chars(self, alphabet: str, count: int) -> str:
        return "".join(self.rng.choice(alphabet) for _ in range(count))

    def digits(self, count: int) -> str:
        return self.chars(string.digits, count)


def ascii_slug(text: str) -> str:
    table = str.maketrans(
        {
            "ä": "a",
            "ö": "o",
            "ü": "u",
            "é": "e",
            "è": "e",
            "à": "a",
            "ñ": "n",
            "ç": "c",
            "í": "i",
            "ó": "o",
            "á": "a",
            "ú": "u",
            "ë": "e",
            "ß": "s",
        }
    )
    return "".join(c for c in text.lower().translate(table) if c.isascii() and c.isalnum()) or "user"


def address(pools: Pools, locale: str) -> str:
    number = pools.rng.randint(1, 240)
    street, city = pools.street(locale), pools.city(locale)
    code = pools.digits(5)
    if locale == "en_US":
        return f"{number} {street}, {city}, {pools.chars(string.ascii_uppercase, 2)} {code}"
    if locale == "en_GB":
        letters = pools.chars(string.ascii_uppercase, 2)
        return f"{number} {street}, {city} {letters}{pools.rng.randint(1, 9)} {pools.digits(1)}{letters[::-1]}"
    if locale == "fr_FR":
        return f"{number} {street}, {code} {city}"
    if locale == "sq_AL":
        return f"{street} {number}, {pools.digits(4)} {city}"
    return f"{street} {number}, {code} {city}"


def dob(pools: Pools, locale: str) -> str:
    day, month, year = pools.rng.randint(1, 28), pools.rng.randint(1, 12), pools.rng.randint(1941, 2006)
    if locale == "en_US":
        return f"{month:02d}/{day:02d}/{year}"
    if locale in ("de_DE", "sq_AL"):
        return f"{day:02d}.{month:02d}.{year}"
    return f"{day:02d}/{month:02d}/{year}"


def phone(pools: Pools, locale: str) -> str:
    shapes = {
        "en_US": "(###) ###-####",
        "en_GB": "+44 20 #### ####",
        "de_DE": "+49 30 ########",
        "fr_FR": "+33 1 ## ## ## ##",
        "es_ES": "+34 9## ### ###",
        "it_IT": "+39 06 #### ####",
        "sq_AL": "+355 6# ### ####",
    }
    return "".join(pools.rng.choice(string.digits) if c == "#" else c for c in shapes[locale])


def luhn_complete(body: str) -> str:
    total = 0
    for i, digit in enumerate(reversed(body)):
        n = int(digit) * (2 if i % 2 == 0 else 1)
        total += n - 9 if n > 9 else n
    return body + str(-total % 10)


def card(pools: Pools) -> str:
    prefix = pools.rng.choice(("4", "51", "55", "34", "37", "6011"))
    size = 15 if prefix in ("34", "37") else 16
    number = luhn_complete(prefix + pools.digits(size - len(prefix) - 1))
    if size == 15:
        return f"{number[:4]} {number[4:10]} {number[10:]}"
    return " ".join(number[i : i + 4] for i in range(0, 16, 4))


def iban(pools: Pools, locale: str) -> str:
    country, length = {
        "en_US": ("GB", 18),
        "en_GB": ("GB", 18),
        "de_DE": ("DE", 18),
        "fr_FR": ("FR", 23),
        "es_ES": ("ES", 20),
        "it_IT": ("IT", 23),
        "sq_AL": ("AL", 24),
    }[locale]
    body = pools.digits(length)
    if country == "GB":
        body = pools.chars(string.ascii_uppercase, 4) + body[4:]
    moved = "".join(str(int(c, 36)) for c in body + country + "00")
    text = f"{country}{98 - int(moved) % 97:02d}{body}"
    return " ".join(text[i : i + 4] for i in range(0, len(text), 4))


def national_id(pools: Pools, locale: str) -> str:
    upper = string.ascii_uppercase
    if locale == "en_GB":
        return (
            f"{pools.chars('ABCEGHJKLMNPRSTWXYZ', 2)} {pools.digits(2)} {pools.digits(2)} {pools.digits(2)} "
            f"{pools.rng.choice('ABCD')}"
        )
    if locale == "sq_AL":
        return f"{pools.rng.choice(upper)}{pools.digits(8)}{pools.rng.choice(upper)}"
    return str(pools.fakes[locale].ssn())


def tax_id(pools: Pools, locale: str) -> str:
    upper = string.ascii_uppercase
    if locale == "en_US":
        return f"{pools.digits(2)}-{pools.digits(7)}"
    if locale == "en_GB":
        return f"{pools.digits(5)} {pools.digits(5)}"
    if locale == "it_IT":
        return (
            f"{pools.chars(upper, 6)}{pools.digits(2)}{pools.rng.choice(upper)}{pools.digits(2)}"
            f"{pools.rng.choice(upper)}{pools.digits(3)}{pools.rng.choice(upper)}"
        )
    if locale == "sq_AL":
        return f"{pools.rng.choice(upper)}{pools.digits(8)}{pools.rng.choice(upper)}"
    return f"{locale[-2:]}{pools.digits(9)}"


def secret(pools: Pools) -> Value:
    alnum = string.ascii_letters + string.digits
    shape = pools.rng.randrange(5)
    if shape == 0:
        return Value(f"sk-{pools.chars(alnum, 32)}", "pattern")
    if shape == 1:
        return Value(f"ghp_{pools.chars(alnum, 36)}", "pattern")
    if shape == 2:
        return Value(f"AKIA{pools.chars(string.ascii_uppercase + string.digits, 16)}", "pattern")
    if shape == 3:
        return Value(f"eyJ{pools.chars(alnum, 20)}.{pools.chars(alnum, 30)}.{pools.chars(alnum, 24)}", "pattern")
    return Value(
        pools.chars(string.ascii_uppercase, 2)
        + pools.chars(string.ascii_lowercase, 5)
        + pools.rng.choice("!#%&*?")
        + pools.digits(3),
        "password",
    )


def value(pools: Pools, kind: str, locale: str) -> Value:
    rng = pools.rng
    upper = string.ascii_uppercase
    if kind == "secret":
        return secret(pools)
    first, last = pools.first(locale), pools.surname(locale)
    slug = f"{ascii_slug(first)}.{ascii_slug(last)}"
    makers: dict[str, Callable[[], str]] = {
        "name": lambda: f"{first} {last}",
        "email": lambda: f"{slug}{rng.choice(('', str(rng.randint(1, 99))))}@{pools.domain()}",
        "phone": lambda: phone(pools, locale),
        "address": lambda: address(pools, locale),
        "dob": lambda: dob(pools, locale),
        "iban": lambda: iban(pools, locale),
        "bank_account": lambda: pools.digits(rng.randint(8, 12)),
        "card": lambda: card(pools),
        "national_id": lambda: national_id(pools, locale),
        "tax_id": lambda: tax_id(pools, locale),
        "passport": lambda: pools.chars(upper, rng.randint(1, 2)) + pools.digits(7),
        "licence": lambda: rng.choice(
            (
                f"{pools.chars(upper, 5)}{pools.digits(6)}{pools.chars(upper, 2)}{pools.digits(2)}",
                f"{rng.choice(upper)}{pools.digits(3)}-{pools.digits(4)}-{pools.digits(4)}",
            )
        ),
        "employee_id": lambda: f"{rng.choice(('EMP', 'E', 'ST'))}-{pools.digits(6)}",
        "customer_id": lambda: f"{rng.choice(('CUS', 'C', 'AC'))}-{pools.digits(7)}",
        "case_id": lambda: f"{rng.choice(('CASE', 'TCK', 'CLM'))}-{rng.randint(2019, 2025)}-{pools.digits(5)}",
        "medical_record": lambda: f"{rng.choice(('MR', 'PT', 'H'))}{pools.digits(8)}",
        "ip": lambda: rng.choice(
            (
                f"{rng.randint(11, 223)}.{rng.randrange(256)}.{rng.randrange(256)}.{rng.randrange(1, 255)}",
                "2001:db8:" + ":".join(pools.chars("0123456789abcdef", 4) for _ in range(6)),
            )
        ),
        "url": lambda: f"https://{pools.domain()}/{rng.choice(('users', 'u', 'profile', 'people'))}/{slug}",
        "username": lambda: rng.choice(("", "@")) + f"{ascii_slug(first)[0]}{ascii_slug(last)}{rng.randint(1, 999)}",
    }
    return Value(makers[kind]())


def odd_form(pools: Pools, kind: str, text: str) -> str:
    rng = pools.rng
    if kind == "name":
        first, _, last = text.partition(" ")
        return f"{last.upper()}, {first}"
    if kind == "email":
        local, _, domain = text.partition("@")
        return f"{local} [at] {domain.replace('.', ' [dot] ')}"
    if kind == "dob":
        day, month, year = (int(p) for p in text.replace(".", "/").split("/"))
        if month > 12:
            day, month = month, day
        months = (
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        )
        return f"{day} {months[month - 1]} {year}"
    if kind in ("phone", "card", "iban"):
        compact = "".join(c for c in text if c.isalnum() or c == "+")
        sep = rng.choice((".", "-", " - "))
        return sep.join(compact[i : i + 3] for i in range(0, len(compact), 3))
    if kind == "address":
        return text.replace(",", "").upper()
    if kind == "url":
        return text.removeprefix("https://")
    if kind in ("bank_account", "national_id", "tax_id"):
        compact = "".join(c for c in text if c.isalnum())
        return " ".join(compact[i : i + 2] for i in range(0, len(compact), 2))
    if kind == "ip":
        return text.replace(".", "[.]").replace(":db8:", ":DB8:")
    return text.lower() if text != text.lower() else text.upper()


def partial_form(kind: str, text: str) -> str:
    if kind == "name":
        return text.split(" ", 1)[1]
    if kind == "email":
        return text.split("@")[0] + "@"
    if kind == "address":
        return text.split(",")[0]
    if kind == "dob":
        parts = text.replace(".", "/").split("/")
        return f"{parts[0]}/{parts[1]}"
    if kind == "url":
        return text.removeprefix("https://").split("/", 1)[1]
    if kind == "secret":
        return text[: max(6, len(text) // 2)]
    if kind == "ip":
        return ".".join(text.split(".")[:3]) if "." in text else text[:19]
    if kind == "username":
        return text[:-2]
    return text[-4:].strip()


def misspelt_form(rng: random.Random, text: str) -> str:
    swaps = [
        i for i in range(1, len(text) - 1) if text[i].isalnum() and text[i + 1].isalnum() and text[i] != text[i + 1]
    ]
    if not swaps:
        return text + text[-1]
    i = rng.choice(swaps)
    return text[:i] + text[i + 1] + text[i] + text[i + 2 :]


def unicode_form(rng: random.Random, text: str) -> str:
    full = str.maketrans(string.digits, "".join(chr(0xFF10 + i) for i in range(10)))
    shapes: list[Callable[[], str]] = [lambda: text[: len(text) // 2] + "\u200b" + text[len(text) // 2 :]]
    if " " in text:
        shapes.append(lambda: text.replace(" ", "\u00a0"))
    if any(c.isdigit() for c in text):
        shapes.append(lambda: text.translate(full))
    return rng.choice(shapes)()


def shaped(pools: Pools, kind: str, form: str, locale: str) -> Value:
    base = value(pools, kind, locale)
    if form == "odd":
        return Value(odd_form(pools, kind, base.text), base.subtype)
    if form == "partial":
        return Value(partial_form(kind, base.text), base.subtype)
    if form == "misspelt":
        return Value(misspelt_form(pools.rng, base.text), base.subtype)
    if form == "unicode":
        return Value(unicode_form(pools.rng, base.text), base.subtype)
    return base


def trap(pools: Pools, template: str) -> str:
    rng = pools.rng
    fills: dict[str, Callable[[], str]] = {
        "product": lambda: pools.draw(lambda: rng.choice(PRODUCTS)),
        "place": lambda: f"{pools.first('en_GB')} {pools.surname('en_GB')}",
        "company": lambda: rng.choice(
            (
                f"{pools.surname('en_US')} & {pools.surname('en_US')}",
                f"{pools.first('en_US')} {pools.surname('en_US')} Holdings",
                f"{pools.surname('de_DE')} GmbH",
            )
        ),
        "version": lambda: f"{rng.randint(1, 12)}.{rng.randrange(30)}.{rng.randrange(40)}",
        "isodate": lambda: f"{rng.randint(2024, 2027)}-{rng.randint(1, 12):02d}-{rng.randint(1, 28):02d}",
        "total": lambda: f"{rng.choice('$€£')}{rng.randint(1, 98)},{rng.randrange(1000):03d}.{rng.randrange(100):02d}",
        "code": lambda: pools.draw(
            lambda: (
                rng.choice(("get", "load", "max", "tmp", "old"))
                + "_"
                + rng.choice(("user", "order", "batch", "index", "queue", "token", "cache"))
                + "_"
                + rng.choice(("id", "list", "count", "name", "v2"))
            )
        ),
        "title": lambda: pools.draw(lambda: rng.choice(TITLES)),
        "statute": lambda: f"{rng.randint(2, 90)}({rng.randint(1, 9)})({rng.choice('abcdef')})",
    }
    for name, make in fills.items():
        if "{" + name + "}" in template:
            return template.replace("{" + name + "}", make())
    raise ValueError(template)


class Cycle:
    def __init__(self, rng: random.Random, items: list[Any]) -> None:
        self.rng = rng
        self.items = items
        self.queue: list[Any] = []

    def next(self) -> Any:
        if not self.queue:
            self.queue = list(self.items)
            self.rng.shuffle(self.queue)
        return self.queue.pop()


class Generator:
    def __init__(self, split: str, seed: int) -> None:
        self.split = split
        self.bank: Bank = BANKS[split]
        self.rng = random.Random(f"{seed}:{split}")
        self.pools = Pools(split, self.rng)
        self.combos = Cycle(self.rng, [(k, f) for k in KINDS for f in FORMS])
        self.layouts = Cycle(self.rng, list(LAYOUTS))
        self.traps = Cycle(self.rng, list(self.bank.traps))

    def slot(self) -> tuple[str, str, Value]:
        kind, form = self.combos.next()
        return kind, form, shaped(self.pools, kind, form, self.rng.choice(LOCALES))

    def sentence(self, writer: Writer) -> None:
        kind, form, made = self.slot()
        writer.add(self.rng.choice(self.bank.openers))
        writer.fill(self.rng.choice(self.bank.carriers[kind]).replace("{v}", "{" + kind + "}"), [(kind, form, made)])

    def trap_sentence(self, writer: Writer) -> None:
        start = writer.length
        writer.add(trap(self.pools, self.traps.next()))
        writer.traps.append((start, writer.length))

    def prose(self, writer: Writer, count: int, padding: int) -> None:
        jobs = ["pii"] * count + ["trap"] * self.rng.randint(1, 2) + ["filler"] * padding
        self.rng.shuffle(jobs)
        for i, job in enumerate(jobs):
            if i:
                writer.add(" ")
            if job == "pii":
                self.sentence(writer)
            elif job == "trap":
                self.trap_sentence(writer)
            else:
                writer.add(self.rng.choice(self.bank.filler))

    def structured(self, writer: Writer, layout: str) -> None:
        bank = self.bank
        writer.add((bank.table_head if layout == "table" else bank.form_head) + "\n" if layout != "log" else "")
        for _ in range(self.rng.randint(3, 5)):
            kind, form, made = self.slot()
            label = bank.labels[kind]
            if layout == "table":
                writer.add(f"{label} | ")
                writer.fill("{" + kind + "}", [(kind, form, made)])
                writer.add(" | yes\n")
            elif layout == "form":
                writer.add(f"{label}: ")
                writer.fill("{" + kind + "}", [(kind, form, made)])
                writer.add("\n")
            else:
                stamp = (
                    f"2026-{self.rng.randint(1, 12):02d}-{self.rng.randint(1, 28):02d}T"
                    f"{self.rng.randrange(24):02d}:{self.rng.randrange(60):02d}:00Z"
                )
                head, _, tail = bank.log_line.replace("{ts}", stamp).replace("{key}", kind).partition("{v}")
                writer.add(head)
                writer.fill("{" + kind + "}", [(kind, form, made)])
                writer.add(tail + "\n")
        self.trap_sentence(writer)

    def foreign(self, writer: Writer) -> None:
        language = self.rng.choice(sorted(self.bank.foreign))
        carriers = list(self.bank.foreign[language])
        self.rng.shuffle(carriers)
        for i, template in enumerate(carriers):
            kind = "name" if "{name}" in template else "address"
            form = self.rng.choice(FORMS)
            if i:
                writer.add(" ")
            writer.fill(template, [(kind, form, shaped(self.pools, kind, form, FOREIGN[language]))])

    def document(self, number: int) -> Document:
        writer = Writer()
        foreign = number % FOREIGN_EVERY == FOREIGN_EVERY - 1
        layout = "prose" if foreign else self.layouts.next()
        if foreign:
            self.foreign(writer)
        elif layout == "prose":
            self.prose(writer, self.rng.randint(2, 4), self.rng.randint(0, 2))
        elif layout == "long":
            writer.add(self.bank.long_head + "\n\n")
            self.prose(writer, self.rng.randint(4, 7), self.rng.randint(30, 45))
        else:
            self.structured(writer, layout)
        return Document(
            f"{self.split}-{number:05d}",
            layout,
            "foreign" if foreign else "en",
            "".join(writer.parts),
            tuple(writer.entities),
            tuple(writer.traps),
        )


def generate(split: str, seed: int, count: int) -> list[Document]:
    generator = Generator(split, seed)
    return [generator.document(n) for n in range(count)]
