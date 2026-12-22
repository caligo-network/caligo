# SOCKS5 front end

`caligod` accepts SOCKS5 connections from programs on the same machine and carries each one through a circuit to an exit. This file is the contract of that port on day 1. It says what later milestones add only where a day-1 reader could expect it already.

The base is RFC 1928 (SOCKS5) and RFC 1929 (username and password). Where this file is stricter than an RFC, this file wins.

Defined elsewhere:

| Fact | Where |
|---|---|
| BEGIN, CONNECTED, DATA, END, XOFF and XON, the END reasons, host names | `docs/spec/wire.md`, section Streams |
| DROP | `docs/spec/wire.md`, section Padding |
| The refused address blocks | `docs/spec/wire.md`, section special_addr |
| Which relays a circuit uses, and when a build is given up | `docs/spec/path.md` |
| The idle limit of a link | `docs/spec/link.md`, section Transport profile |

All integers are big-endian. Byte values are hexadecimal when written `0x`.

## Listener

| Item | Value |
|---|---|
| Address | `127.0.0.1`, IPv4 loopback only |
| Port | 9350 over TCP |
| Open client connections | at most 1,024; one more is accepted and closed at once, without a byte |
| Time from accept to a complete request | at most 30 s, then the connection is closed without a reply |
| Time from the request to the reply | at most 60 s, then reply `0x06` |

The port number can be changed in the configuration. The address cannot leave loopback: `caligod` refuses to start with any other address.

`caligod` does not know which user or program opened a connection. Every program on the machine can use the port. SOCKS-only mode has no kill switch: a program that does not use the port, or that falls back to a direct connection, is not protected.

The daemon reads each message in full by its own length fields before it acts, with one exception. It judges the first byte of the greeting, the first byte of the username and password message and the first 4 bytes of the request as soon as they are there, and does not wait for the rest if they are refused: the length of a message of another version or address type is not known. It never reads past the end of the request until it has sent a success reply. Bytes that a client sends early stay in the kernel's socket buffer.

## Greeting

**Client to daemon**, 2 to 257 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | version, `0x05` |
| 1 | 1 | number of methods, n |
| 2 | n | methods |

If the first byte is not `0x05`, the daemon closes the connection and sends nothing. That covers SOCKS4 (`0x04`), HTTP and any other protocol that a web page could make a browser send to the port.

**Daemon to client**, 2 bytes: `0x05`, then the chosen method.

| Offered methods | Chosen |
|---|---|
| contain `0x02` (username and password) | `0x02`, also when `0x00` is offered |
| contain `0x00` but not `0x02` | `0x00` (no authentication) |
| neither, or n = 0 | `0xFF`, then the daemon closes the connection |

`0x02` wins because a client that offers a credential wants to be isolated by it.

**Username and password**, only after method `0x02`. Client to daemon, 3 to 513 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | version, `0x01` |
| 1 | 1 | username length, u |
| 2 | u | username |
| 2 + u | 1 | password length, p |
| 3 + u | p | password |

The daemon accepts every credential, an empty username or password included, and answers `0x01 0x00`. The credential is not checked against anything. It has one use: the isolation key below. If the version is not `0x01`, the daemon answers `0x01 0x01` and closes the connection.

## CONNECT

**Request**, client to daemon, 8 to 262 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | version, `0x05` |
| 1 | 1 | command |
| 2 | 1 | reserved, `0x00` |
| 3 | 1 | address type |
| 4 | a | address |
| 4 + a | 2 | port |

| Address type | Address | Goes into BEGIN as |
|---|---|---|
| `0x01` | 4 bytes | host type IPv4, the same 4 bytes |
| `0x03` | length byte 1 to 255, then the name | a name, or an address if the text is one (below) |
| `0x04` | 16 bytes | host type IPv6, the same 16 bytes; an IPv4-mapped address goes as host type IPv4 with its last 4 bytes |

CONNECT (`0x01`) is the only command.

**Hostnames are passed through.** The name goes to the exit in BEGIN, and the exit resolves it. `caligod` contains no resolver, calls none of the system's and sends no DNS message of its own. No failure makes it resolve a name locally.

**Name rules**, applied in this order to address type `0x03`:

1. If the text is a dotted-quad IPv4 address or an IPv6 address in RFC 4291 text form without brackets or zone, the daemon converts it and goes on as for type `0x01` or `0x04`.
2. One trailing dot is removed.
3. ASCII letters are made lower case.
4. A name whose last label is `caligo`, `onion`, `alt`, `local` or `localhost` is refused with `0x04`. Such a name means nothing to an exit, and an exit must never see one. Day 1 cannot reach .caligo services.
5. The name must satisfy the rules for host names in `docs/spec/wire.md`, section Streams. If it does not, the reply is `0x01`. Those rules refuse numeric names such as `127.1`, which some resolvers read as addresses.

The family preference in BEGIN follows the host type that is sent: 6 for host type IPv6, and 4 for host type IPv4 and for a name. An IPv4-mapped literal such as `::ffff:8.8.8.8` is sent as host type IPv4, so its preference is 4. Port 0 is refused with `0x01`.

**Reply**, daemon to client, always 10 bytes:

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | version, `0x05` |
| 1 | 1 | reply code |
| 2 | 1 | reserved, `0x00` |
| 3 | 1 | address type, `0x01` |
| 4 | 4 | `0.0.0.0` |
| 8 | 2 | port 0 |

The bound address is always zero, because CONNECTED carries none and the client has no use for the exit's address.

The daemon sends reply `0x00` only after the exit's CONNECTED has arrived. Success before that, with the first application bytes sent beside BEGIN, is the optimistic mode of milestone M1a.

**After success** the connection and the stream are one byte pipe:

- Bytes from the client become DATA, and DATA becomes bytes to the client, in order and unchanged.
- When the client reads too slowly, the daemon sends XOFF and XON as the wire format says. When the circuit is slower than the client, the daemon stops reading from the client. It never drops bytes and never buffers without a limit.
- When the client closes its connection or its sending direction, the daemon sends what it has already read, then END with reason DONE, and closes the connection. END closes both directions, so a client that closes its sending direction early gives up the rest of the answer.
- When END or the loss of the circuit arrives, the daemon writes out what it has received and closes the connection. For END with reason DONE that is an ordinary close; for every other reason and for a lost circuit it is a reset, so a cut transfer does not look complete.
- A link with no traffic closes after the idle limit of `docs/spec/link.md`. While a circuit has an open stream, the daemon sends a DROP message to its last hop whenever it has sent nothing on that circuit for 30 s.

## Isolation key

Each connection has one isolation key:

| Method | Key |
|---|---|
| `0x00` | the single key "no credential" |
| `0x02` | the pair (username, password), as the exact bytes received |

Two keys are equal only if the method, the username and the password are all equal byte for byte. The username `ab` with the password `c` is not the username `a` with the password `bc`, and an empty username with an empty password is not the key "no credential".

**Rules:**

1. A stream runs only on a circuit that belongs to its own key.
2. A circuit gets its key from its first stream and keeps it until it closes. A circuit built ahead of need has no key and has carried no stream.
3. The first stream of a key therefore never shares a circuit with a stream of another key.
4. A circuit takes new streams for 10 minutes after its first one, and no more than the wire format allows at a time. Further streams of the same key get a new circuit; streams already open stay where they are.
5. At most 128 keys have an open circuit. For one more, the daemon closes the circuits of the key that has been without a stream the longest. If every key has an open stream, the reply is `0x01`.
6. The daemon forgets a key when its last circuit closes. It never writes a credential to disk, to a log or to the network.

The key is not a secret that opens anything, because every credential is accepted. It is compared as plain bytes.

**What day 1 does not isolate.** On day 1 the credential is the only isolation. Two sites opened with the same credential share circuits, and so do two sites opened with no credential. The exit sees both sites on one circuit and can tell that one client visits both. A program that wants two sites kept apart must use two credentials. Isolation per destination host comes with milestone M1a: from then on two hosts under one credential no longer share a circuit. Until it ships, no text about Caligo may claim it.

Isolation separates circuits, not entry points. Every circuit of the daemon goes through the same guard, which sees the client's address whatever the key is.

## Refusals

A refusal is a 10-byte reply with a non-zero code, after which the daemon closes the connection. It never tries a direct connection instead. So that the client can read the reply, the daemon first ends only its sending direction, then discards what still arrives for at most 1 s, and then closes.

**Refused by the daemon, before any circuit is used:**

| Cause | Reply |
|---|---|
| First byte of the greeting is not `0x05` | none, closed |
| No acceptable method | `0x05 0xFF`, closed |
| Wrong version in the username and password message | `0x01 0x01`, closed |
| The connection ends, or 30 s pass, before the request is complete, and the bytes that are judged early (section Listener) are good | none, closed |
| Version in the request is not `0x05`, or the reserved byte is not `0x00` | `0x01` |
| BIND (`0x02`) or UDP ASSOCIATE (`0x03`) | `0x07` |
| RESOLVE (`0xF0`) or RESOLVE_PTR (`0xF1`), Tor's extensions that ask the proxy to resolve a name | `0x07` |
| Any other command | `0x07` |
| Unknown address type | `0x08` |
| Name length 0, a name that breaks the name rules, or port 0 | `0x01` |
| A name whose last label is `caligo`, `onion`, `alt`, `local` or `localhost` | `0x04` |
| No consensus yet, or no free isolation key | `0x01` |

The daemon checks version, reserved byte, command and address type in that order, on the first 4 bytes, as soon as these have arrived, and answers the first fault it finds. A client that sends `05 02 00 01` and waits therefore gets `0x07` at once.

**Requests for local resolution are refused.** That is what the RESOLVE and RESOLVE_PTR rows mean: the port never hands an address back for a name, so no program can use it to get an address and then connect outside Caligo. The opposite case cannot be seen from here. A program that resolves a name itself and then asks for the address has already leaked the name to its own resolver, and its request looks like any other address. Programs must be set to pass the name: `curl --socks5-hostname`, never `curl --socks5`, and `socks5_remote_dns` in Firefox-based browsers.

**Refused by the network.** An END that arrives before CONNECTED becomes a reply by its reason:

| END reason | Reply | Meaning in RFC 1928 |
|---|---|---|
| MISC | `0x01` | general failure |
| DONE | `0x01` | general failure |
| RESOLVE_FAILED | `0x04` | host unreachable |
| CONNECT_REFUSED | `0x05` | connection refused |
| EXIT_POLICY | `0x02` | not allowed by the ruleset |
| TIMEOUT | `0x06` | TTL expired |
| NO_ROUTE | `0x03` | network unreachable |
| RESET | `0x05` | connection refused |
| RESOURCE_LIMIT | `0x01` | general failure |
| NOT_DIRECTORY | `0x01` | general failure |
| any other value | `0x01` | general failure |

If no circuit can be built, or it closes before CONNECTED, the reply is `0x01`. If the 60 s pass first, the reply is `0x06`, and the daemon sends END with reason DONE for the stream it gives up.

**Internal addresses.** On day 1 the exit refuses every address that `special_addr` refuses, whether it came as a literal or out of its resolver, and answers END with EXIT_POLICY, which becomes `0x02`. From M1a the daemon itself also refuses such a literal before any circuit is used, so that an address inside the user's network does not reach an exit at all.

**Logs.** The daemon logs no destination, no credential and no client port. It may count refusals per reply code.
