import re

ATOM_CAP = 6
SHORTEST_ATOM = 4
SUBJECT_CAP = 8

CLAUSE = re.compile(r"(?i)(;\s+|,\s+(?:and|but|while|whereas|although|so|which)\s+|\s+while\s+)")
VERB = r"(?:is|are|was|were|has|have|had|will|would|can|could|may|did|does|[a-z]{2,}ed)\b"
PREDICATE = re.compile(rf"\s+and\s+(?=(?:(?:also|then|later)\s+)?{VERB})")
FIRST_VERB = re.compile(rf"\b{VERB}")


def long_enough(text: str) -> bool:
    return len(text.split()) >= SHORTEST_ATOM


def clauses(sentence: str) -> list[str]:
    pieces = CLAUSE.split(sentence.strip().rstrip(".!?"))
    parts = [pieces[0]]
    for joint, piece in zip(pieces[1::2], pieces[2::2], strict=True):
        if "which" in joint.lower():
            atom = f"It {piece}"
        else:
            atom = piece
        if long_enough(parts[-1]) and long_enough(atom):
            parts.append(atom)
        else:
            parts[-1] += joint + piece
    return parts


def predicates(clause: str) -> list[str]:
    pieces = PREDICATE.split(clause)
    verb = FIRST_VERB.search(pieces[0])
    subject = pieces[0][: verb.start()].strip() if verb else ""
    if not subject or len(subject.split()) > SUBJECT_CAP:
        return [clause]
    parts = [pieces[0]]
    for piece in pieces[1:]:
        if long_enough(parts[-1]) and len(piece.split()) >= SHORTEST_ATOM - 1:
            parts.append(f"{subject} {piece}")
        else:
            parts[-1] += f" and {piece}"
    return parts


def close(atom: str) -> str:
    atom = atom.strip()
    return atom[0].upper() + atom[1:] + "."


def atoms(sentences: list[str]) -> list[str]:
    out: list[str] = []
    for sentence in sentences:
        parts = [part for clause in clauses(sentence) for part in predicates(clause)]
        out.extend([sentence] if len(parts) < 2 else [close(part) for part in parts])
    return out
