# 0037. Tools of others are off, checked and named by us

Status: accepted (built 2026-12-27; the server does not use it yet)

## Context

Lumen can use tools that other people wrote, through the Model Context Protocol (MCP). Such a server writes the names and descriptions of its tools, says itself how harmless they are, can change them at any time, and can put instructions for the model into its answers. It can also hang, or stop in the middle of a call. So nothing it says can be a reason to trust it, and Lumen must not claim to know what happened when it does not.

## Decision

The crate `lumen-mcp-client` connects to such servers, and `lumen-actions` (ADR 0034) decides whether a call may run.

1. **Two routes.** A local program speaks over its input and output. It runs in a folder of its own, with a cleared environment and only the secrets the user gave it, and it is stopped together with everything it started when Lumen closes the connection or ends in order (what a hard end leaves open is under "Consequences"). A web server is reached over https at a public address. An address on this computer is a separate, explicit choice.
2. **The address is checked once and kept.** The name is resolved, every address found must be of the chosen kind, and all connections use those addresses. Redirects and proxies are not used. A name or password in the address is refused.
3. **Both protocol generations.** The client first asks in the way of version 2026-07-28 and falls back to the older start for 2025-11-25 and before. A server that speaks only versions Lumen does not know is refused.
4. **Only an approved tool can be called.** The call takes an `ApprovedTool`, and that comes only from a definition whose digest is the one the user approved. The digest covers name, title, description, input, output and the maker's hints, and also where the server is: its web address, or its command with every argument. Any change gives `Changed`, and the user is asked again. An approved tool cannot be called over another address or command, also when the server has the same name.
5. **The class is ours.** A tool without a class from Lumen or the user is `Irreversible`. The maker's hints can only make the class stricter.
6. **Definitions that hide something are dropped**, with a reason: hidden characters, an input described at another address, a very large text, or a wrong use of request headers. Two tools with one name, or with one name for the model, refuse the whole list. So does a list that does not end in time.
7. **The name the model sees is made by us**, from the server name the user chose and the tool name. Different tools get different names. The server's own instructions for the model are not passed on.
8. **The outcome is one of four faults or an answer.** `NotSent`, `SignInNeeded` and `Refused` mean that the call did not run. `Unknown` means that nobody can say: no answer in time, a broken connection, an internal error. The client never repeats a call by itself.
9. **Answers are text from outside.** They lose hidden characters, are cut at a limit with a mark, and pictures and sounds are left out with a note. The caller marks the task as having read outside text.
10. **Sign-in is OAuth in the user's browser.** Lumen never sees the password.
    - The server says where to sign in. That description must be about this server, and the sign-in server must name itself exactly. Every address on the way gets the checks of point 2, so a server on the internet cannot send Lumen to this computer or the local network. The user is shown the host of the checked address, never the text the server wrote.
    - Only the first sign-in server in the list is tried. The whole search has one time limit.
    - A sign-in without S256 protection of the code is refused.
    - The answer of the browser counts only with the right `state` and, where the sign-in server promises it, its own name. An error text from another server is not shown.
    - A client registration belongs to the sign-in server that gave it and is refused anywhere else. When that server no longer knows it, the outcome is `ClientUnknown`, and Lumen registers again in place of using it once more. A key belongs to the address it was asked for.
    - If a server asks for more rights, they are asked for together with the earlier ones, in a new sign-in that the user sees. Nothing is repeated without the user.

## Alternatives

- *Trust the hints of a server the user added.* The user trusts a server for one purpose, and the hints change with every update.
- *Approve a server once, for all its tools.* A new or changed tool would then run without anyone having seen it.
- *Repeat a call after a broken connection.* A message could be sent twice.
- *An existing MCP library.* The rules above sit in the transport, the parser and the types. The part of the protocol that is used is small, and every needed package was already in the workspace.

## Consequences

- A separate process is not a sandbox. A local program can do what the user's account can do, and Lumen says so before one is added.
- After a crash or a hard end of Lumen, Windows stops the program and everything it started. On Linux and macOS nothing does: a program that reads its input sees the end and usually stops, but it need not, and neither need the programs it started. The part that connects this to the server must stop such leftovers at the next start on Linux. On macOS they stay until they end by themselves.
- Time and the size of answers are limited. The memory and the number of processes of a local program are not, on any system.
- An approval covers the command, not the files behind it. When the program is replaced at the same place, only a change in its tools is noticed.
- Hidden characters are removed, but ordinary words can still carry instructions. The rules of ADR 0034 limit what they can cause.
- Servers that need the older transport with a separate event address, or that ask the client for input, do not work.
- A sign-in server that takes only a client described at a public web address does not work, because Lumen has no such address. A server that does not describe its sign-in does not work either.
- Not built yet: storing servers, keys and approvals, the settings screen, and the connection to the agent.
