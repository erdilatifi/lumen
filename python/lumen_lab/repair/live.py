import argparse
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

from lumen_lab.repair.arms import TRIES, Launch, Question, Setup, ask, launcher
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.records import StepFailed
from lumen_lab.repair.store import ReplyStore

Row = tuple[dict[str, Any], dict[str, Any]]
Item = tuple[str, Question, dict[str, str]]


def run_scripted(
    items: list[Item], arm: str, launch: Launch, proxy: ReplayProxy, check: Callable[[str, Row], None] | None = None
) -> tuple[dict[str, Row], dict[str, str]]:
    rows: dict[str, Row] = {}
    errors: dict[str, str] = {}
    pending = list(items)
    tries = 0
    while pending:
        with launch(arm) as client:
            while pending:
                key, question, script = pending[0]
                tries += 1
                proxy.script = script
                try:
                    row = ask(client, proxy, question, arm)
                    assert row is not None
                    if check:
                        check(key, row)
                except StepFailed as error:
                    if tries == TRIES:
                        errors[key] = str(error)
                        pending.pop(0)
                        tries = 0
                    break
                finally:
                    proxy.script = {}
                rows[key] = row
                pending.pop(0)
                tries = 0
    return rows, errors


def add_setup(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--models", required=True, type=Path)
    parser.add_argument("--generator-url", required=True, help="llama-server base URL ending in /v1/")
    parser.add_argument("--generator", required=True, help="model name sent to the generator")
    parser.add_argument("--work", required=True, type=Path, help="folder outside git for replies and texts")


def setup_of(args: argparse.Namespace, data: Path) -> Setup:
    return Setup(binary=args.binary, data=data, models=args.models, generator=args.generator)


def with_data(setup: Setup, data: Path) -> Setup:
    return replace(setup, data=data)


def proxy_of(args: argparse.Namespace) -> ReplayProxy:
    return ReplayProxy(ReplyStore(args.work / "replies.jsonl"), args.generator_url)


def launch_of(setup: Setup, proxy: ReplayProxy) -> Launch:
    return launcher(setup, proxy.url)
