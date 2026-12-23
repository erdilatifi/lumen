BUDGET_MS = 20_000
QUEUE_NEAR_BUDGET_SHARE = 0.7
MEDIAN_WAIT_SHARE = 0.5
THROUGHPUT_KEPT_SHARE = 0.75


def problems(
    *,
    vus,
    requests,
    answered,
    failed,
    refused,
    rate_limited,
    server_refused,
    median_served_ms,
    lighter,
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
    if refused:
        found.extend(unwarranted(vus, refused, median_served_ms, lighter))
    if lighter and answered and lighter["answered"]:
        floor = lighter["answered"] * THROUGHPUT_KEPT_SHARE
        if answered < floor:
            found.append(f"{answered} answers, under {floor:.0f}: throughput fell as the load grew")
    if not serves_after:
        found.append("the server did not answer once the load had stopped")
    return found


def unwarranted(vus, refused, median_served_ms, lighter):
    if not lighter or not lighter["median_ms"]:
        return [f"{refused} refusals with no lighter load to justify them"]
    found = []
    queued_ms = lighter["median_ms"] * vus / lighter["vus"]
    if queued_ms < BUDGET_MS * QUEUE_NEAR_BUDGET_SHARE:
        found.append(f"{refused} refusals although the lighter load predicts a {queued_ms:.0f} ms wait")
    if median_served_ms is None or median_served_ms < BUDGET_MS * MEDIAN_WAIT_SHARE:
        found.append(f"{refused} refusals although the median answer took {median_served_ms} ms")
    return found
