from __future__ import annotations

import json
import os
import re
import uuid
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

from lumen_lab import experiments
from lumen_lab.trainmcp import config, jobside
from lumen_lab.trainmcp.bundle import SECRET_VALUE, bundle
from lumen_lab.trainmcp.providers import Kaggle, Provider

RESERVE = 60 * 60
MAX_HOURS = 12.0
LOG_TAIL = 200
SECRET_ENV = ("HF_TOKEN", "KAGGLE_API_TOKEN", "KAGGLE_KEY")


def redact(text: str, env: Mapping[str, str]) -> str:
    for name in SECRET_ENV:
        if len(env.get(name, "")) >= 8:
            text = text.replace(env[name], "[redacted]")
    return SECRET_VALUE.sub("[redacted]", text)


class Tools:
    def __init__(
        self,
        providers: Mapping[str, Provider] | None = None,
        store: Callable[[str], jobside.Store] = jobside.HubStore,
        env: Mapping[str, str] | None = None,
        home: Path | None = None,
        root: Path | None = None,
    ) -> None:
        self.providers: Mapping[str, Provider] = providers or {"kaggle": Kaggle()}
        self.store = store
        self.env = os.environ if env is None else env
        self.home = home or Path.home()
        self.root = (root or Path.cwd()).resolve()

    @property
    def state_dir(self) -> Path:
        return Path(self.env.get("LUMEN_TRAINMCP_HOME") or self.home / ".lumen-trainmcp")

    def _inside(self, path: str, base: Path | None = None) -> Path:
        base = base or self.root
        resolved = (base / path).resolve()
        if not resolved.is_relative_to(base):
            raise ValueError(f"{path!r} is outside the working folder")
        if base == self.root and any(part.startswith(".") for part in resolved.relative_to(base).parts):
            raise ValueError(f"{path!r} is in a hidden folder or file, where credentials live")
        return resolved

    def _require_new(self, experiment: dict[str, Any]) -> None:
        given = {key: value for key, value in experiment.items() if value is not None}
        if not {"subsystem", "config"} <= set(given) <= {"subsystem", "config", "rerun_of", "prereg"}:
            raise ValueError("experiment takes subsystem and config, and rerun_of with prereg for a rerun")
        if not all(isinstance(value, str) for value in given.values()):
            raise ValueError("every value of experiment is a string")
        experiments.require_new(
            self.root,
            given["subsystem"],
            self._inside(given["config"]),
            given.get("rerun_of"),
            given.get("prereg"),
        )

    def _jobs(self) -> dict[str, dict[str, str]]:
        path = self.state_dir / "jobs.json"
        return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}

    def _job(self, job_id: str) -> tuple[dict[str, str], Provider]:
        job = self._jobs().get(job_id)
        if job is None:
            raise ValueError(f"unknown job {job_id!r}")
        config.require(job["provider"], self.env, self.home)
        return job, self.providers[job["provider"]]

    def _lock(self, run: str, holder: str, provider: str) -> jobside.Lock:
        return jobside.Lock(self.store(self.env["LUMEN_TRAIN_STATE_REPO"]), run, holder, provider)

    def providers_status(self) -> dict[str, Any]:
        result: dict[str, Any] = {
            "hugging_face": config.hub_missing(self.env, self.home) or "configured",
            "colab": "not wrapped: use googlecolab/colab-mcp with the notebook open in the browser",
        }
        for name, check in config.CHECKS.items():
            missing = check(self.env, self.home)
            if missing:
                result[name] = {"configured": False, "fix": missing}
                continue
            try:
                quota = self.providers[name].quota()
            except Exception as error:
                quota = f"not available: {redact(str(error), self.env)}"
            result[name] = {"configured": True, "quota": quota}
        return result

    def submit(
        self,
        provider: str,
        run: str,
        entry_script: str,
        config_values: dict[str, Any] | None = None,
        max_hours: float = 3.0,
        include: list[str] | None = None,
        requirements: str | None = None,
        options: dict[str, Any] | None = None,
        experiment: dict[str, Any] | None = None,
    ) -> dict[str, str]:
        config.require(provider, self.env, self.home)
        if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,39}", run):
            raise ValueError("a run name is up to 40 characters of a-z, 0-9 and hyphens")
        if not 0 < max_hours <= MAX_HOURS:
            raise ValueError(f"max_hours must be above 0 and at most {MAX_HOURS:.0f}")
        options = options or {}
        service = self.providers[provider]
        job_id = f"{provider}-{run}-{uuid.uuid4().hex[:8]}"
        ref = service.ref(run, job_id, options)
        max_seconds = int(max_hours * 3600)
        job = {
            "run": run,
            "holder": job_id,
            "service": provider,
            "repo": self.env["LUMEN_TRAIN_STATE_REPO"],
            "config": config_values or {},
            "max_seconds": max_seconds,
        }
        script = bundle(
            job,
            self._inside(entry_script),
            [self._inside(p) for p in include or []],
            self._inside(requirements) if requirements else None,
        )
        if experiment is not None:
            self._require_new(experiment)
        lock = self._lock(run, job_id, provider)
        if not lock.acquire(RESERVE):
            holder = lock.live_holder()
            if holder is None:
                raise ValueError(f"could not take the lock for run {run!r}; try again")
            raise ValueError(f"run {run!r} is held by {holder}; stop that job or wait for it")
        try:
            service.submit(ref, script, max_seconds, options)
        except BaseException:
            lock.release()
            raise
        jobs = self._jobs()
        jobs[job_id] = {"provider": provider, "run": run, "ref": ref}
        self.state_dir.mkdir(parents=True, exist_ok=True)
        pending = self.state_dir / "jobs.json.tmp"
        pending.write_text(json.dumps(jobs, indent=2), encoding="utf-8")
        pending.replace(self.state_dir / "jobs.json")
        return {"job_id": job_id, "ref": ref}

    def status(self, job_id: str) -> dict[str, Any]:
        job, service = self._job(job_id)
        holder = self._lock(job["run"], job_id, job["provider"]).live_holder()
        return {**job, "state": redact(service.status(job["ref"]), self.env), "lock_holder": holder}

    def logs(self, job_id: str, tail: int = LOG_TAIL) -> str:
        job, service = self._job(job_id)
        lines = redact(service.logs(job["ref"]), self.env).splitlines()
        return "\n".join(lines[-max(1, tail) :])

    def fetch_outputs(self, job_id: str, dest: str | None = None) -> dict[str, Any]:
        job, service = self._job(job_id)
        base = self.root / ".lumen" / "trainmcp"
        folder = self._inside(dest or job["run"], base)
        folder.mkdir(parents=True, exist_ok=True)
        store = self.store(self.env["LUMEN_TRAIN_STATE_REPO"])
        hub = store.download(job["run"], folder) if isinstance(store, jobside.HubStore) else []
        return {"folder": str(folder), "hub": hub, "service": service.outputs(job["ref"], folder)}

    def stop(self, job_id: str) -> str:
        job, service = self._job(job_id)
        lock = self._lock(job["run"], job_id, job["provider"])
        killed = service.stop(job["ref"])
        marked = lock.request_stop(release=killed)
        if killed:
            return "stopped"
        if marked:
            return "stop requested; the job ends within about a minute of its next lock check"
        return "this job no longer holds the run, so there is nothing to stop"
