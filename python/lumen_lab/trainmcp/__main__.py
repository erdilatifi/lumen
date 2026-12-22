from __future__ import annotations

import contextlib
import functools
import sys
from collections.abc import Callable
from typing import Any

from lumen_lab.trainmcp.tools import Tools, redact

INSTRUCTIONS = (
    "Starts checker training on free Kaggle T4s. Call providers_status first. "
    "One run name is held by one job at a time. Never ask the user for a token."
)


def quiet(function: Callable[..., Any], tools: Tools, error_type: type[Exception]) -> Callable[..., Any]:

    @functools.wraps(function)
    def call(*args: Any, **kwargs: Any) -> Any:
        with contextlib.redirect_stdout(sys.stderr):
            try:
                return function(*args, **kwargs)
            except (Exception, SystemExit) as error:
                raise error_type(redact(f"{type(error).__name__}: {error}", tools.env)) from None

    return call


def build(tools: Tools) -> Any:
    from mcp.server.mcpserver import MCPServer
    from mcp.server.mcpserver.exceptions import ToolError

    server = MCPServer("lumen-train", instructions=INSTRUCTIONS)
    for function in (
        tools.providers_status,
        tools.submit,
        tools.status,
        tools.logs,
        tools.fetch_outputs,
        tools.stop,
    ):
        server.tool(description=DESCRIPTIONS[function.__name__])(quiet(function, tools, ToolError))
    return server


DESCRIPTIONS = {
    "providers_status": "Which services are configured, and the GPU quota left where the service reports it.",
    "submit": (
        "Start a training script on 'kaggle' under a run name. config_values reaches the script "
        "as the JSON file in LUMEN_CONFIG; write finished files to LUMEN_OUTPUT_DIR. include: extra files placed "
        "next to the script. requirements: a pip file with hashes. options: kernel, gpu, datasets, "
        "kernel_sources. experiment: for a run whose result a preregistration judges, subsystem and config (a JSON "
        "file with data and model); a repeat of a rejected experiment is refused unless rerun_of names it and prereg "
        "is a new preregistration. Never put a token in any of these."
    ),
    "status": "The service's state for a job, and who holds its run lock.",
    "logs": "The last lines of a job's log.",
    "fetch_outputs": "Download a run's finished files into .lumen/trainmcp/<run>.",
    "stop": "Stop a job. Kaggle has no stop call, so the job ends at its next lock check.",
}


def main() -> None:
    build(Tools()).run("stdio")


if __name__ == "__main__":
    main()
