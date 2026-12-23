REFUSAL_EVIDENCE_SHARE = 0.5


def problems(
    *,
    requests,
    answered,
    failed,
    refused,
    rate_limited,
    server_refused,
    slowest_served_ms,
    budget_ms,
    serves_after,
):
    found = []
    if failed != 0:
        found.append(f"{failed} responses were neither an answer nor a budget refusal")
    if not answered:
        found.append("nothing was answered")
    if rate_limited != 0:
        found.append(f"{rate_limited} requests were rate limited")
    if None in (requests, answered, failed) or requests != answered + failed + refused + rate_limited:
        found.append(f"{requests} requests do not match the outcomes counted")
    if refused != server_refused:
        found.append(f"the client saw {refused} refusals and the server counted {server_refused}")
    floor = budget_ms * REFUSAL_EVIDENCE_SHARE
    if refused and (slowest_served_ms is None or slowest_served_ms < floor):
        found.append(
            f"{refused} refusals although the slowest response took {slowest_served_ms} ms, "
            f"under {floor:.0f} ms of the {budget_ms} ms budget"
        )
    if not serves_after:
        found.append("the server did not answer once the load had stopped")
    return found
