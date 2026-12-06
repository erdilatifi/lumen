from lumen_verify import _sidecar, check

PASSAGE = "The cache is flushed when the server stops."

first = check(PASSAGE, [PASSAGE])
sidecar = _sidecar._sidecar
second = check("The moon is made of green cheese.", [PASSAGE])
assert first["status"] == "supported", first
assert second["status"] == "unsupported", second
assert _sidecar._sidecar is sidecar, "a second sidecar was started"
print("python-check: ok, one sidecar for two calls")
