const unreachable = /failed to fetch|networkerror|load failed|network request failed/i;
const bareStatus = /^(?:HTTP (\d{3})|(?:Internal Server Error|Bad Gateway|Service Unavailable|Gateway Timeout))$/;
const sourcePrefix = /^(?:not found|invalid input|conflict|configuration|model|storage|llm policy|forbidden|upstream): /i;

export function plainError(error: unknown): string {
  const message = (error instanceof Error ? error.message : String(error)).trim();
  if (unreachable.test(message)) return "Lumen is not answering. Check that it is still running, then try again.";
  if (!message || bareStatus.test(message)) return "Something went wrong inside Lumen. Try again.";
  const said = message.replace(sourcePrefix, "");
  return said === message ? message : said.charAt(0).toUpperCase() + said.slice(1);
}
