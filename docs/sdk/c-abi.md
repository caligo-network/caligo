# Caligo SDK: C ABI

This is the contract of `libcaligo`, the library that puts Caligo inside a game. It covers ABI version 1.0: 21 functions, 3 structs, the event kinds, the status flags, the return codes and the configuration. `caligo.h`, the C# binding and the ABI test are built from `docs/sdk/abi-v1.toml`, which holds the same facts for a program to read (section Manifest). If the two files disagree, that is a bug in one of them, and the ABI test must fail on it.

Defined elsewhere:

| Fact | Where |
|---|---|
| The byte format of a TLV blob | `docs/spec/wire.md`, section TLV |
| What the channel types guarantee, the tick batch, how the memory caps act | `docs/spec/game.md` |
| Session ids, tickets, slots, host registration, budgets, CLASH, loss of the meeting relay | `docs/spec/hub.md` |
| Region classes, E, thin pools, the conditions of four status flags | `docs/spec/path.md` |
| The studio record, the game id, the network root, the fallback list | `docs/spec/dir.md` |
| The identity fingerprint | `docs/spec/link.md`, section Identity fingerprint |
| The I/O loop, both threads' work, clocks, expiries, the kind of wakeup handle per platform | `docs/spec/io.md` |

**When something works.** All of ABI 1.0 is in the library from day 1, so a game links against one set of symbols. Some parts have no network feature behind them yet. The tables say from which milestone a part is live: day 1, M1a, M1b, M2 or Cloud alpha. Until then a function returns UNAVAILABLE after it has checked its arguments, an event is not raised and a status flag stays 0. `caligo_request` is the one exception and says so itself.

**Short names.** The text writes INVALID_ARG for `CALIGO_ERR_INVALID_ARG`, RECV for `CALIGO_EVENT_RECV` and E_UNREACHABLE for `CALIGO_STATUS_E_UNREACHABLE`. The header has only the long names.

## Rules for every call

1. **Types.** All targets are 64-bit, so `size_t` and pointers have 8 bytes. The calling convention is the platform's C convention. The byte order of numbers in structs is the machine's own.
2. **The context token.** A `caligo_ctx *` is a token. The library looks it up in its table of live contexts and never reads memory through it. NULL, a freed context or any other value gives INVALID_ARG. Tokens are not reused while the process runs.
3. **Handles.** `session`, `peer`, `msg` and `op` are `uint64_t` handles. They come from one counter per context, start at 1 and are never reused, so a stale handle cannot name something new. 0 is never a handle. A handle means nothing in another context.
4. **Handles are not wire ids.** A handle never equals or reveals a session id, slot or peer id on the wire, and it is not the same on two machines. A game that needs a common name for a player sends one itself. The only wire id a game sees is the 16-byte session id, which the host reads from SESSION_OPEN and which a player passes to `caligo_ticket_request`.
5. **Buffers.** The caller owns every buffer it passes, in both directions. The library reads or writes it only during the call and keeps no pointer to it. No pointer into the library's memory is ever handed out. An input buffer must not overlap an output buffer.
6. **Pointers.** An output pointer must not be NULL. An input pointer may be NULL only if its length is 0, and a function that needs data then returns INVALID_ARG. Alignment must fit the type.
7. **Outputs on failure.** When a call fails, a valid output pointer to one value or one struct gets 0 (NULL for a context, all bytes 0 for a struct). The one exception is `out_len` after TOO_BIG. The event array of `caligo_poll` and the byte buffers of `caligo_msg_read` and `caligo_last_error` are not touched by a call that fails.
8. **Checks.** A call checks in this order and returns the first failure: the context, a panicked context (PANICKED), pointers and arguments (INVALID_ARG), sizes (TOO_BIG), the feature (UNAVAILABLE), bootstrap (NOT_BOOTSTRAPPED), what only the consensus can answer, which concerns `caligo_host_open` alone (first a session budget over the maximum, INVALID_ARG, then G1 without G1_AVAILABLE, UNAVAILABLE), the session (CLOSED, then BAD_STATE), the peer (NO_PEER), limits (WOULD_BLOCK), memory (NO_MEMORY). `caligo_ctx_new` has its own order, given with the function.
9. **After an error.** A call that fails has changed nothing, except that it set the last error text. The same call may be made again at once. PANICKED is the only error that ends a context. Each function below says what a second call does.
10. **Two kinds of failure.** The return value says whether the library accepted the call. What the network does later arrives as an event. An accepted operation or session always ends with exactly one closing event (section Events).

## Return codes

Functions that return `int32_t` return `CALIGO_OK` or one of the negative codes. `caligo_poll` returns a count of 0 or more, or a negative code.

| Name | Value | Meaning |
|---|---|---|
| `CALIGO_OK` | 0 | Done, or accepted. |
| `CALIGO_ERR_INVALID_ARG` | -1 | An argument is wrong: a bad token, NULL, an unknown flag, a value out of range, a malformed configuration or ticket. The same call will fail again. |
| `CALIGO_ERR_BAD_STATE` | -2 | The call is right but not now, or not for this role: the session is not open yet, or only the host may do this. |
| `CALIGO_ERR_WOULD_BLOCK` | -3 | A queue, a limit or a rate is full. Nothing was queued. Try again later, for example after the next poll. |
| `CALIGO_ERR_TOO_BIG` | -4 | Too many bytes. For `caligo_msg_read` and `caligo_last_error`: the caller's buffer is too small, the needed size is in `out_len`, and the message or text is kept. For every other function: the input is over its limit, and nothing was taken. |
| `CALIGO_ERR_NO_PEER` | -5 | The peer handle does not name a peer that is now in this session. |
| `CALIGO_ERR_CLOSED` | -6 | The session handle does not name a live session, because it has ended or never existed. In an event: the session, ticket or peer is gone. |
| `CALIGO_ERR_PANICKED` | -7 | A bug stopped the context. It is poisoned: free it and create a new one. |
| `CALIGO_ERR_ABI_MISMATCH` | -8 | The caller was built for another major version, or for a newer minor version than the library's. |
| `CALIGO_ERR_NO_MEMORY` | -9 | An allocation failed. The context goes on working. |
| `CALIGO_ERR_NOT_BOOTSTRAPPED` | -10 | The context has no valid consensus yet. Wait for BOOTSTRAPPED. |
| `CALIGO_ERR_UNAVAILABLE` | -11 | The feature, network or service is not there: a part that is not live yet, G1 in a pool that is not diverse or on a studio-run host, a network this build refuses, admission that refuses or does not answer. |
| `CALIGO_ERR_VERIFY_FAILED` | -12 | A file of the package does not match the Caligo log. Only `caligo_verify_package` returns it. |
| `CALIGO_ERR_POOL_TOO_SMALL` | -13 | No pool of relays for E or for the meeting relay passes the caps after filtering (`docs/spec/path.md`, section Pool size). Only in SESSION_CLOSED. |
| `CALIGO_ERR_CLASH` | -14 | This context's E is too close to the host's E, in a mesh to the E of any other peer, or to the meeting relay, or from M1a in the family of the game's admission operator, and so is the backup E. Only in SESSION_CLOSED. |

A later minor version may add codes. A game treats an unknown negative code as a failure that is not worth a retry.

## Constants

| Name | Type | Value | Use |
|---|---|---|---|
| `CALIGO_ABI_VERSION` | `uint32_t` | 1 | the version of this header: minor × 65,536 + major |
| `CALIGO_CONFIG_MAX` | `size_t` | 8192 | bytes of a context or host configuration |
| `CALIGO_PATH_MAX` | `size_t` | 1024 | bytes of a path |
| `CALIGO_REQUEST_MAX` | `size_t` | 65536 | bytes of a request, and of an answer |
| `CALIGO_GRANT_MAX` | `size_t` | 4096 | bytes of an issuance grant |
| `CALIGO_TICKET_MAX` | `size_t` | 24576 | bytes of a ticket |
| `CALIGO_SESSION_ID_LEN` | `size_t` | 16 | bytes of a wire session id |
| `CALIGO_LOBBY_MAX` | `size_t` | 1024 | bytes of lobby metadata |
| `CALIGO_UNRELIABLE_MAX` | `size_t` | 1429 | bytes of a US or U message |
| `CALIGO_RELIABLE_MAX` | `size_t` | 1048576 | bytes of an RO message |
| `CALIGO_CHANNELS_MAX` | `uint32_t` | 16 | channels per session |
| `CALIGO_SEND_QUEUE_MAX` | `size_t` | 4194304 | bytes in the send queue of a context |
| `CALIGO_SEND_PEER_MAX` | `size_t` | 1114112 | bytes in the send queue for one peer |
| `CALIGO_SEND_PEER_SHARE` | `size_t` | 16384 | bytes of the send queue kept free for each of up to 64 peers |
| `CALIGO_SEND_SHARED_MAX` | `size_t` | 3145728 | bytes of the send queue that all peers together use above their shares |
| `CALIGO_MESSAGE_CHARGE` | `size_t` | 64 | bytes charged for each queued message on top of its length |
| `CALIGO_SESSIONS_MAX` | `uint32_t` | 8 | live sessions per context |
| `CALIGO_OPS_MAX` | `uint32_t` | 16 | pending operations per context |
| `CALIGO_POLL_MAX` | `uint32_t` | 4096 | events that one poll writes |
| `CALIGO_VS_INPUT_MAX` | `size_t` | 1024 | bytes of one verified-session input |
| `CALIGO_VS_HASH_LEN` | `size_t` | 32 | bytes of a checkpoint hash |
| `CALIGO_LAST_ERROR_MAX` | `size_t` | 256 | bytes of the last error text |
| `CALIGO_SEND_FLUSH` | `uint32_t` | 1 | flag of `caligo_send`: send now, do not wait for the tick |
| `CALIGO_REQUEST_DOMAIN_MASK` | `uint32_t` | 3 | bits 0 and 1 of the flags of `caligo_request` |
| `CALIGO_REQUEST_ACCOUNT` | `uint32_t` | 1 | identity domain ACCOUNT |
| `CALIGO_REQUEST_PSEUDONYM` | `uint32_t` | 2 | identity domain PSEUDONYM |
| `CALIGO_REQUEST_ANON` | `uint32_t` | 3 | identity domain ANON |
| `CALIGO_ROLE_PLAYER` | `int32_t` | 0 | role in `code`: a player |
| `CALIGO_ROLE_HOST` | `int32_t` | 1 | role in `code`: the host |
| `CALIGO_LANE_NONE` | `uint8_t` | 0 | no lane in use yet |
| `CALIGO_LANE_G1` | `uint8_t` | 1 | lane G1: the meeting relay sees the player's IP address |
| `CALIGO_LANE_G2` | `uint8_t` | 2 | lane G2: the player's own E stands in between |
| `CALIGO_CHANNEL_RO` | `uint8_t` | 1 | channel type RO, reliable and ordered |
| `CALIGO_CHANNEL_US` | `uint8_t` | 2 | channel type US, unreliable and sequenced |
| `CALIGO_CHANNEL_U` | `uint8_t` | 3 | channel type U, unreliable |
| `CALIGO_CHANNEL_REDUNDANT` | `uint8_t` | 1 | channel flag: repeat the previous tick in spare bytes |
| `CALIGO_GENRE_NONE` | `uint8_t` | 0 | no preset |
| `CALIGO_GENRE_FPS` | `uint8_t` | 1 | shooters |
| `CALIGO_GENRE_RACING` | `uint8_t` | 2 | racing |
| `CALIGO_GENRE_FIGHTING` | `uint8_t` | 3 | fighting games |
| `CALIGO_GENRE_VR` | `uint8_t` | 4 | VR |
| `CALIGO_GENRE_MOBA` | `uint8_t` | 5 | MOBA |
| `CALIGO_GENRE_SPORTS` | `uint8_t` | 6 | sports |
| `CALIGO_GENRE_COOP` | `uint8_t` | 7 | co-op |
| `CALIGO_GENRE_RTS` | `uint8_t` | 8 | real-time strategy |
| `CALIGO_GENRE_TURN_BASED` | `uint8_t` | 9 | turn-based games |
| `CALIGO_TRUST_STANDARD` | `uint8_t` | 1 | trust profile `standard` |
| `CALIGO_TRUST_HIGH_ENTRY` | `uint8_t` | 2 | trust profile `high-trust-entry` |
| `CALIGO_TRUST_HIGH_ENDS` | `uint8_t` | 3 | trust profile `high-trust-ends` |
| `CALIGO_NETWORK_PUBLIC` | `uint8_t` | 1 | the public network |
| `CALIGO_NETWORK_TEST` | `uint8_t` | 2 | a test network |
| `CALIGO_NETWORK_LOOPBACK` | `uint8_t` | 3 | no network, contexts of one process |
| `CALIGO_MODE_STAR` | `uint8_t` | 1 | all peers talk to the host |
| `CALIGO_MODE_MESH` | `uint8_t` | 2 | every peer talks to every other |
| `CALIGO_KIND_PLAYER` | `uint8_t` | 1 | a player hosts |
| `CALIGO_KIND_STUDIO` | `uint8_t` | 2 | the studio runs this host |

The session id length, the ticket and lobby limits, the message limits and the charge per message repeat facts of `hub.md`, `wire.md` and `game.md`, because a caller needs them at compile time.

## Structs

`caligo_event`, 56 bytes, alignment 8:

```c
typedef struct caligo_ctx caligo_ctx;

typedef struct {
    uint32_t kind;
    int32_t code;
    uint64_t session;
    uint64_t peer;
    uint64_t msg;
    const uint8_t *data;
    uint32_t len;
    uint8_t channel;
    uint8_t reserved[3];
    double time;
} caligo_event;
```

| Field | Type | Offset | Size | Meaning |
|---|---|---|---|---|
| `kind` | `uint32_t` | 0 | 4 | event kind |
| `code` | `int32_t` | 4 | 4 | by kind (section Events) |
| `session` | `uint64_t` | 8 | 8 | session handle, or the operation handle for the three kinds that end an operation, or 0 |
| `peer` | `uint64_t` | 16 | 8 | peer handle or 0 |
| `msg` | `uint64_t` | 24 | 8 | message handle or 0 |
| `data` | `const uint8_t *` | 32 | 8 | always NULL in ABI version 1 |
| `len` | `uint32_t` | 40 | 4 | bytes of the message `msg`, or 0 |
| `channel` | `uint8_t` | 44 | 1 | channel number for RECV, else 0 |
| `reserved` | `uint8_t[3]` | 45 | 3 | 0 |
| `time` | `double` | 48 | 8 | seconds since `caligo_ctx_new`, when the event was queued |

`time` runs on the clock that keeps counting in suspend (`docs/spec/io.md`, section Timers). It is local and never leaves the machine.

`caligo_peer_stats`, 16 bytes, alignment 4:

```c
typedef struct {
    uint32_t rtt_us;
    uint32_t jitter_us;
    uint32_t loss_ppm;
    uint8_t relays;
    uint8_t lane;
    uint16_t reserved;
} caligo_peer_stats;
```

| Field | Type | Offset | Size | Meaning |
|---|---|---|---|---|
| `rtt_us` | `uint32_t` | 0 | 4 | smoothed round trip to the peer in microseconds, rounded up to a multiple of 5,000; 0 means not measured yet |
| `jitter_us` | `uint32_t` | 4 | 4 | variation of the round trip in microseconds, rounded up to a multiple of 1,000; 0 means not measured yet |
| `loss_ppm` | `uint32_t` | 8 | 4 | packets from the peer that did not arrive, in parts per million of the last 1,000 expected ones, so a multiple of 1,000; at most 1,000,000 |
| `relays` | `uint8_t` | 12 | 1 | relays between this machine and the peer that belong to this side, the meeting relay included: 1 in G1, 2 in G2 |
| `lane` | `uint8_t` | 13 | 1 | this side's lane |
| `reserved` | `uint16_t` | 14 | 2 | 0 |

The rounding only stops casual use. A game can time its own messages more finely. `relays` and `lane` describe this side only, because the lane of another player is not this player's to know.

`caligo_status`, 8 bytes, alignment 4:

```c
typedef struct {
    uint32_t flags;
    uint8_t region_class;
    uint8_t meet_families;
    uint8_t lane;
    uint8_t reserved;
} caligo_status;
```

| Field | Type | Offset | Size | Meaning |
|---|---|---|---|---|
| `flags` | `uint32_t` | 0 | 4 | status flags |
| `region_class` | `uint8_t` | 4 | 1 | this client's region class by the numbers of `docs/spec/path.md`, 0 before it is known |
| `meet_families` | `uint8_t` | 5 | 1 | independent families in the pool of meeting relays, 255 for 255 or more, 0 before bootstrap |
| `lane` | `uint8_t` | 6 | 1 | the lane this context uses, `CALIGO_LANE_NONE` before bootstrap |
| `reserved` | `uint8_t` | 7 | 1 | 0 |

## Functions

Every entry has the same parts. "Any thread" means any thread of the process at any time, also while other threads are in the same or another function. A signal handler is not allowed. The codes are complete: a function returns no other.

### caligo_abi_version

```c
uint32_t caligo_abi_version(void);
```

Returns the version of the loaded library: minor × 65,536 + major. ABI 1.0 is 1, ABI 1.1 will be 65,537. A binding compares it at load: the major must be equal, and the library's minor must be at least the binding's.

- **Thread:** any. **Buffers:** none. **Codes:** none, it cannot fail.
- **Again:** returns the same value.

### caligo_ctx_new

```c
int32_t caligo_ctx_new(const uint8_t *cfg, size_t cfg_len, caligo_ctx **out);
```

Creates a context from a context configuration (section Configuration), starts its two threads and begins to bootstrap. It returns before the network is reached. BOOTSTRAPPED follows.

- **Thread:** any. It opens files of the SDK store and starts threads, which normally takes some milliseconds. If another process holds the lock of the store, it waits for up to 1 s. A game therefore calls it from a thread that draws no frames, or while it loads. It never waits for the network.
- **Buffers:** the caller owns `cfg`. `out` receives the token, which the caller must give to `caligo_ctx_free`.
- **Order of checks:** pointers, size, the blob's version byte, `CALIGO_CFG_ABI_VERSION`, the rest of the blob, the feature, the store, the threads. The ABI version is read before any other item, so a caller that is too new gets ABI_MISMATCH and not a complaint about an item that this library does not know.

| Code | When |
|---|---|
| OK | the context exists |
| INVALID_ARG | `cfg` or `out` is NULL, or the configuration is malformed, incomplete or out of range |
| TOO_BIG | `cfg_len` is over `CALIGO_CONFIG_MAX` |
| ABI_MISMATCH | the major differs, or the caller's minor is newer than the library's |
| UNAVAILABLE | this build refuses the network, the trust profile is not live, the store cannot be opened or locked within 1 s, or the system refuses a thread, a socket or a wakeup object |
| NO_MEMORY | an allocation failed |
| PANICKED | a bug; no context exists |

- **Again after an error:** no context exists and nothing has to be freed. A new call starts from the beginning. The text is in `caligo_last_error` with a NULL context.

### caligo_ctx_free

```c
void caligo_ctx_free(caligo_ctx *ctx);
```

Ends the context. New calls with the token fail from this moment. Calls that other threads have already entered finish first. Then the library sends each open session one close message without waiting for an answer, stops both threads, drops every message and event, wipes the secrets, closes the wakeup handle and returns.

- **Thread:** any. It waits for the two threads to finish the piece of work they are in, normally well under 100 ms. It never waits for the network.
- **Buffers:** none. **Codes:** none, it returns nothing.
- **Stop waiting first:** no thread may still wait on the wakeup handle.
- **Again:** NULL, a freed token or any other unknown value does nothing. Freeing a poisoned context is allowed and is the only way to get rid of it.

### caligo_wakeup_handle

```c
int32_t caligo_wakeup_handle(caligo_ctx *ctx, int64_t *out);
```

Gives the handle that becomes ready when events wait, for a program that sleeps between polls. The kind of handle per platform and the order of clearing are in `docs/spec/io.md`, section Wakeup.

- **Thread:** any.
- **Buffers:** the caller owns `out`. The library owns the handle. The caller only waits on it, and never reads, writes, resets or closes it. It is valid until `caligo_ctx_free` is called.

| Code | When |
|---|---|
| OK | `out` holds the handle |
| INVALID_ARG | bad token, or `out` is NULL |
| PANICKED | the context is poisoned |

- **Again:** returns the same handle for the life of the context. A failed call has no effect.

### caligo_poll

```c
int32_t caligo_poll(caligo_ctx *ctx, caligo_event *out, uint32_t cap);
```

Moves the oldest events into `out`, at most `cap` and at most `CALIGO_POLL_MAX`, and returns their number. 0 means that nothing waits. It never waits.

- **Thread:** any. Each event goes to exactly one caller. The order of events holds only if one thread polls at a time, so a game should poll from one thread.
- **Buffers:** the caller owns `out`, an array of `cap` events. The library writes the first n entries and leaves the others alone. The events hold no pointers. The messages they name stay in the library until they are read or released.

| Code | When |
|---|---|
| a count from 0 to 4,096 | that many events were written |
| INVALID_ARG | bad token, `out` is NULL, or `cap` is 0 |
| PANICKED | the context is poisoned, and its ERROR event has been delivered |

- **Again after INVALID_ARG:** nothing was taken from the queue. **After PANICKED:** every later poll returns PANICKED. The first poll after a context has been poisoned returns 1 and writes the ERROR event (section Safety).

### caligo_msg_read

```c
int32_t caligo_msg_read(caligo_ctx *ctx, uint64_t msg, uint8_t *buf, size_t cap, size_t *out_len);
```

Copies one message into the caller's buffer and frees it, in one call (section Copy-out reads).

- **Thread:** any. If two threads read the same message, one gets it and the other gets INVALID_ARG.
- **Buffers:** the caller owns `buf`, with room for `cap` bytes, and `out_len`. `buf` may be NULL if `cap` is 0. Bytes of `buf` after the message are not touched.

| Code | When |
|---|---|
| OK | the message is in `buf`, its length is in `out_len`, and the handle is gone |
| INVALID_ARG | bad token, `out_len` is NULL, `buf` is NULL with `cap` above 0, or `msg` names no message |
| TOO_BIG | `cap` is smaller than the message; the needed size is in `out_len`, nothing was copied, and the message is kept |
| PANICKED | the context is poisoned |

- **Again after TOO_BIG:** the same call with a buffer of at least `out_len` bytes succeeds. **After OK:** INVALID_ARG, because the message is gone. **After INVALID_ARG:** the same error.

### caligo_msg_release

```c
int32_t caligo_msg_release(caligo_ctx *ctx, uint64_t msg);
```

Frees a message without reading it.

- **Thread:** any. **Buffers:** none.

| Code | When |
|---|---|
| OK | the message is gone |
| INVALID_ARG | bad token, or `msg` names no message |
| PANICKED | the context is poisoned |

- **Again after OK or INVALID_ARG:** INVALID_ARG. A double release harms nothing.

### caligo_request

```c
int32_t caligo_request(caligo_ctx *ctx, uint32_t flags, const uint8_t *req, size_t len, uint64_t *op);
```

Sends `len` opaque bytes to the studio's backend through the studio's admission service. The backend never sees an IP address. The answer arrives as RESPONSE.

Bits 0 and 1 of `flags` name the identity domain. All other bits must be 0.

| Value | Domain | What it says to the backend | Live |
|---|---|---|---|
| 0 | none | refused with INVALID_ARG, so that a caller always chooses | |
| 1 | ACCOUNT | the request carries the player's account, such as a login token | M1a |
| 2 | PSEUDONYM | the request is signed by the player's pseudonym for this game | M1a |
| 3 | ANON | the request names nobody | day 1 |

The domains use separate circuits, so the network does not link them. The bytes still can: a login token inside an ANON request names the player.

- **Thread:** any.
- **Buffers:** the caller owns `req` and `op`. The bytes are copied before the call returns.

| Code | When |
|---|---|
| OK | accepted; `op` holds the operation, which ends with one RESPONSE |
| INVALID_ARG | bad token, NULL, `len` is 0, an unknown flag bit, or domain 0 |
| TOO_BIG | `len` is over `CALIGO_REQUEST_MAX` |
| UNAVAILABLE | the domain is not live |
| NOT_BOOTSTRAPPED | BOOTSTRAPPED has not been raised |
| WOULD_BLOCK | a request was accepted less than 1 s ago, or `CALIGO_OPS_MAX` operations are pending |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again:** after WOULD_BLOCK the same call succeeds once the second has passed or an operation has ended. Two accepted calls are two requests, also with the same bytes.
- **Day 1:** the admission service does not forward requests yet. An ANON request is accepted, and its RESPONSE has the code UNAVAILABLE. The loopback network answers with the same bytes.

### caligo_credential_request

```c
int32_t caligo_credential_request(caligo_ctx *ctx, const uint8_t *grant, size_t len, uint64_t *op);
```

Exchanges an issuance grant, which the studio's login backend signed, for an anonymous credential of this period. The library keeps the credential in its store and uses it by itself. The game never sees it.

- **Thread:** any.
- **Buffers:** the caller owns `grant` and `op`. The bytes are copied before the call returns.

| Code | When |
|---|---|
| OK | accepted; `op` ends with one CREDENTIAL_READY |
| INVALID_ARG | bad token, NULL, or `len` is 0 |
| TOO_BIG | `len` is over `CALIGO_GRANT_MAX` |
| UNAVAILABLE | credentials are not live (before M1a) |
| NOT_BOOTSTRAPPED | BOOTSTRAPPED has not been raised |
| WOULD_BLOCK | a credential request is already pending, or `CALIGO_OPS_MAX` operations are |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again:** after CREDENTIAL_READY with a failure code, a new call with the same grant is allowed. If this period's credential is already in the store, the call is accepted and CREDENTIAL_READY follows with code 0 and without network traffic.

### caligo_host_open

```c
int32_t caligo_host_open(caligo_ctx *ctx, const uint8_t *cfg, size_t len, uint64_t *session);
```

Registers a new session with this context as its host, from a host configuration (section Configuration).

- **Thread:** any.
- **Buffers:** the caller owns `cfg` and `session`.

| Code | When |
|---|---|
| OK | accepted; `session` holds the handle. SESSION_OPEN follows, or SESSION_CLOSED if it fails |
| INVALID_ARG | bad token, NULL, a malformed configuration, or a capacity over the limit of its mode or kind; after the bootstrap check, also a session budget over the network's maximum (`docs/spec/hub.md`, section Budgets) |
| TOO_BIG | `len` is over `CALIGO_CONFIG_MAX` |
| UNAVAILABLE | the lane is G1 and the host kind is studio, or the region class is not known; after the bootstrap check, also if the lane is G1 and G1_AVAILABLE is not set |
| NOT_BOOTSTRAPPED | BOOTSTRAPPED has not been raised |
| WOULD_BLOCK | `CALIGO_SESSIONS_MAX` sessions are live |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again:** each accepted call opens another session. After SESSION_CLOSED a new call starts a new registration, which counts against the hourly limit of the admission service. The library itself retries a registration where `hub.md` allows it, before it reports a failure.

### caligo_ticket_request

```c
int32_t caligo_ticket_request(caligo_ctx *ctx, const uint8_t session_id[16], uint64_t *op);
```

Asks the admission service for a ticket to the session with this wire session id. The game gets the id from its lobby or from an invitation.

- **Thread:** any.
- **Buffers:** the caller owns `session_id`, exactly 16 bytes, and `op`.

| Code | When |
|---|---|
| OK | accepted; `op` ends with one TICKET_READY |
| INVALID_ARG | bad token or NULL |
| NOT_BOOTSTRAPPED | BOOTSTRAPPED has not been raised |
| WOULD_BLOCK | `CALIGO_OPS_MAX` operations are pending |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again:** each accepted call asks for another ticket. An id that names no session is not an error of the call: TICKET_READY then has the code CLOSED.

### caligo_join

```c
int32_t caligo_join(caligo_ctx *ctx, const uint8_t *ticket, size_t len, uint64_t *session);
```

Joins a session with a ticket. `ticket` is the exact message of a TICKET_READY event of the same context. The session's private keys stay in the context that asked, so a ticket is useless in any other. The game treats it as opaque.

- **Thread:** any.
- **Buffers:** the caller owns `ticket` and `session`. The bytes are copied before the call returns.

| Code | When |
|---|---|
| OK | accepted; `session` holds the handle. SESSION_OPEN follows, or SESSION_CLOSED if it fails |
| INVALID_ARG | bad token, NULL, or `len` is 0 |
| TOO_BIG | `len` is over `CALIGO_TICKET_MAX` |
| UNAVAILABLE | the region class is not known |
| NOT_BOOTSTRAPPED | BOOTSTRAPPED has not been raised |
| WOULD_BLOCK | `CALIGO_SESSIONS_MAX` sessions are live |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

The ticket's content is checked on the `caligo-crypto` thread, not in the call. A ticket that does not verify, or that belongs to another context, ends in SESSION_CLOSED with INVALID_ARG. In lane G1 this check also decides whether the session allows G1, by its host kind and by the pool from which its meeting relay was drawn (`docs/spec/hub.md`, section G1 and the host kind). If not, the session ends in SESSION_CLOSED with UNAVAILABLE. The flag G1_AVAILABLE plays no part in a join, because the session can belong to another region class than this client.

- **Again:** a ticket works for one call. A second join with the same ticket is accepted and ends in SESSION_CLOSED with INVALID_ARG. To join again after SESSION_CLOSED, ask for a new ticket. If another player has taken the place in the ticket before the join, the library gets one new ticket by itself and goes on with it (`docs/spec/hub.md`, section HUB_JOIN). While the session is open, the library uses the ticket again by itself if the circuit is lost (section Threading).

### caligo_send

```c
int32_t caligo_send(caligo_ctx *ctx, uint64_t session, uint64_t peer, uint8_t channel,
                    uint32_t flags, const uint8_t *data, size_t len);
```

Queues one message to one peer. The message leaves with the next tick, in one packet with the peer's other messages of that tick (`docs/spec/game.md`, section Framing). With `CALIGO_SEND_FLUSH` everything queued for the peer leaves now. All other flag bits must be 0.

**Flush only.** With `CALIGO_SEND_FLUSH`, `data` NULL and `len` 0, no message is added and what is queued leaves now. `channel` must be 0. Only in this form may `peer` be 0, which flushes every peer of the session. An engine adapter sends without the flag during the frame and makes one such call at its end. There is no empty message: `len` 0 in any other form is INVALID_ARG.

- **Thread:** any. Messages on one RO or US channel keep the order of the calls only if one thread sends on it.
- **Buffers:** the caller owns `data`. The bytes are copied before the call returns.

| Code | When |
|---|---|
| OK | queued; for US and U that is no promise that it arrives |
| INVALID_ARG | bad token, NULL data, `len` 0 without the flush-only form, an unknown flag, or a channel that the configuration does not have |
| TOO_BIG | `len` is over `CALIGO_RELIABLE_MAX` on an RO channel, or over `CALIGO_UNRELIABLE_MAX` on a US or U channel |
| CLOSED | the session is not live, or `caligo_session_close` was called |
| BAD_STATE | the session has not raised SESSION_OPEN yet |
| NO_PEER | `peer` is not in the session |
| WOULD_BLOCK | the send queue has no room for this message to this peer (section Threading); another peer can still have room |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again after WOULD_BLOCK:** the message was not queued. The game drops it or sends it again later, and goes on sending to the other peers. A flush-only call never returns WOULD_BLOCK.

### caligo_peer_stats_get

```c
int32_t caligo_peer_stats_get(caligo_ctx *ctx, uint64_t session, uint64_t peer, caligo_peer_stats *out);
```

Reads the newest measurements for one peer.

- **Thread:** any. **Buffers:** the caller owns `out`.

| Code | When |
|---|---|
| OK | `out` is filled; a value of 0 can mean "not measured yet" |
| INVALID_ARG | bad token, or `out` is NULL |
| CLOSED | the session is not live |
| BAD_STATE | the session has not raised SESSION_OPEN yet |
| NO_PEER | `peer` is not in the session |
| PANICKED | the context is poisoned |

- **Again:** always allowed; it reads the values of that moment.

### caligo_status_get

```c
int32_t caligo_status_get(caligo_ctx *ctx, caligo_status *out);
```

Reads the context's status (section Status flags). It works before bootstrap.

- **Thread:** any. **Buffers:** the caller owns `out`.

| Code | When |
|---|---|
| OK | `out` is filled |
| INVALID_ARG | bad token, or `out` is NULL |
| PANICKED | the context is poisoned |

- **Again:** always allowed; it reads the values of that moment.

### caligo_kick

```c
int32_t caligo_kick(caligo_ctx *ctx, uint64_t session, uint64_t peer, int32_t reason);
```

Removes a peer from a session. Only the host can do it, in a star and in a mesh. `reason` is a number of 1 or more that the game chooses. The peer sees it as `code` of its SESSION_CLOSED, or CLOSED if the message with the number is lost. This context gets PEER_LEFT with the same number. The other peers of a mesh do not learn the number (PEER_LEFT in section Events). Messages that are still queued for the peer are dropped.

- **Thread:** any. **Buffers:** none.

| Code | When |
|---|---|
| OK | the peer is out; its handle takes no more sends |
| INVALID_ARG | bad token, or `reason` is below 1 |
| CLOSED | the session is not live |
| BAD_STATE | the session has not raised SESSION_OPEN yet, or this context is not its host |
| NO_PEER | `peer` is not in the session |
| PANICKED | the context is poisoned |

- **Again after OK:** NO_PEER. A kick does not ban: whether the player gets another ticket is the studio's decision.

### caligo_session_close

```c
int32_t caligo_session_close(caligo_ctx *ctx, uint64_t session);
```

Leaves a session, or ends it for everyone if this context is the host. It also cancels a session that has not opened yet. Messages that are still queued for sending are dropped, so a game that needs its last message to arrive waits for the peer's answer first. Messages that were already received stay readable. SESSION_CLOSED with code 0 follows.

- **Thread:** any. **Buffers:** none.

| Code | When |
|---|---|
| OK | the session is closing |
| INVALID_ARG | bad token |
| CLOSED | the session is not live, or this function was already called for it |
| PANICKED | the context is poisoned |

- **Again after OK:** CLOSED. There is still only one SESSION_CLOSED event.

### caligo_vs_input

```c
int32_t caligo_vs_input(caligo_ctx *ctx, uint64_t session, uint32_t tick, const uint8_t *input, size_t len);
```

Adds this player's input of one tick to the signed input chain of a verified session. `len` may be 0 for a tick without input.

**A peer that is behind does not hold up the others.** Inputs are not charged to the send queue. The library keeps every input until each of the other peers has acknowledged it or has left, and sends each peer the inputs it lacks, in order. So a peer that was behind catches up from the kept inputs. The inputs that one peer lacks, the new one included, add up to at most `CALIGO_SEND_PEER_MAX`, each with its length plus `CALIGO_MESSAGE_CHARGE`. They are kept once for all peers, so this is the limit for a session as well. For a new input:

- If it fits for every other peer, it is accepted.
- If it fits for some of them, it is accepted, and the library ends its session with each of the others, as after an error in `docs/spec/game.md`, section Framing. This context gets PEER_LEFT with CLOSED for each of them. What they see is in section Events, PEER_LEFT.
- If it fits for none, the call returns WOULD_BLOCK, and nothing changes for any peer. With several peers it is then more likely that this machine's own connection was lost.

- **Thread:** any. **Buffers:** the caller owns `input`. The bytes are copied before the call returns.

| Code | When |
|---|---|
| OK | the input is in the chain |
| INVALID_ARG | bad token, or `input` is NULL with `len` above 0 |
| TOO_BIG | `len` is over `CALIGO_VS_INPUT_MAX` |
| UNAVAILABLE | verified sessions are not live (before M2) |
| CLOSED | the session is not live |
| BAD_STATE | the session has not raised SESSION_OPEN yet, is not a verified session, or `tick` is not above the last tick of the chain |
| WOULD_BLOCK | it does not fit for any other peer (above) |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again after OK with the same tick:** BAD_STATE, because two inputs for one tick would be proof of cheating. After WOULD_BLOCK the input is not in the chain and was sent to nobody, and the same call must be repeated before a later tick is added.

### caligo_vs_checkpoint

```c
int32_t caligo_vs_checkpoint(caligo_ctx *ctx, uint64_t session, uint32_t tick, const uint8_t hash[32]);
```

Exchanges the hash of the game state at a tick with the other peers of a verified session. The hash is kept and sent like an input of 32 bytes, in the order of the calls, and the rules of `caligo_vs_input` for a peer that is behind hold for it as well.

- **Thread:** any. **Buffers:** the caller owns `hash`, exactly 32 bytes.

| Code | When |
|---|---|
| OK | the hash is queued |
| INVALID_ARG | bad token, or `hash` is NULL |
| UNAVAILABLE | verified sessions are not live (before M2) |
| CLOSED | the session is not live |
| BAD_STATE | the session has not raised SESSION_OPEN yet, is not a verified session, or `tick` is not above the tick of the last checkpoint |
| WOULD_BLOCK | it does not fit for any other peer (`caligo_vs_input`) |
| NO_MEMORY | an allocation failed |
| PANICKED | the context is poisoned |

- **Again after OK with the same tick:** BAD_STATE. After WOULD_BLOCK the hash was sent to nobody, and the same call may be repeated.

### caligo_verify_package

```c
int32_t caligo_verify_package(const uint8_t *dir_utf8, size_t len);
```

Checks every native library of the engine package in the folder `dir_utf8` against the log proofs that the package carries. It is for the editor and the build, not for a running game. It catches accidents. It cannot catch an attacker who replaced the whole package, because the check comes from inside it.

- **Thread:** any. It reads files, so it can take seconds. It is the only function that does.
- **Buffers:** the caller owns `dir_utf8`, an absolute path in UTF-8 without a terminator.

| Code | When |
|---|---|
| OK | every native file matches its proof |
| INVALID_ARG | NULL, `len` is 0, not UTF-8, a zero byte, or not an absolute path |
| TOO_BIG | `len` is over `CALIGO_PATH_MAX` |
| UNAVAILABLE | the package check is not live (before M2) |
| VERIFY_FAILED | a file is missing, cannot be read, has no proof or does not match it |
| NO_MEMORY | an allocation failed |
| PANICKED | a bug; no context is involved, so nothing is poisoned |

- **Again:** always allowed; it reads the files again. The text is in `caligo_last_error` with a NULL context. A build must treat every code but OK as a failure. Before M2 a build hook skips the check instead of accepting UNAVAILABLE as a pass.

### caligo_last_error

```c
int32_t caligo_last_error(caligo_ctx *ctx, uint8_t *buf, size_t cap, size_t *out_len);
```

Copies a short English text about the last call that failed, for a developer's log.

- With a context: the last failure of any call on that context, from any thread. With several threads the text may belong to another thread's call.
- With NULL: the last failure on the calling thread of a call without a context, which is `caligo_ctx_new`, `caligo_verify_package`, or any function that was given a bad token.

The text is one of a fixed list in the library, with at most the number of a configuration type added. It never holds an address, an id, a path, a name or a byte of a message, so it can go into a log. It is UTF-8 without a terminator, at most `CALIGO_LAST_ERROR_MAX` bytes, and not part of the ABI: programs compare codes, never texts.

- **Thread:** any.
- **Buffers:** the caller owns `buf` and `out_len`. `buf` may be NULL if `cap` is 0.

| Code | When |
|---|---|
| OK | the text is in `buf` and its length in `out_len`; length 0 means that nothing has failed yet |
| INVALID_ARG | a token that is neither NULL nor live, `out_len` is NULL, or `buf` is NULL with `cap` above 0 |
| TOO_BIG | `cap` is too small; the needed size is in `out_len`, and the text is kept |
| PANICKED | a bug inside this call |

- **Again:** reading does not clear the text, and a failure of this function does not replace it. It also works on a poisoned context.

## Copy-out reads

Received bytes stay in the library until the game copies them out. `caligo_event.data` is always NULL in ABI version 1. It exists so that the struct keeps its 56 bytes.

1. RECV carries the message handle in `msg` and the length in `len`. TICKET_READY, RESPONSE and the host's SESSION_OPEN carry their bytes the same way.
2. The game calls `caligo_msg_read` with a buffer of at least `len` bytes, or `caligo_msg_release` if it does not want the message.
3. After either call the handle is gone. Every message must get one of the two, or it counts against the caps for ever.

If the buffer is too small, `caligo_msg_read` returns TOO_BIG, writes the needed size to `out_len` and keeps the message. A call with `buf` NULL and `cap` 0 is therefore a way to ask for the size.

This costs one copy. It buys that no pointer into the library ever crosses the boundary, so a mistake in a binding cannot read freed memory that by then holds another player's words.

**Caps.** Messages from peers that the game has not read or released are charged against two caps, together with messages that are still being put together. The charge is the length plus `CALIGO_MESSAGE_CHARGE`, so many tiny messages cannot fill the event queue. The defaults are 2 MiB per peer and 8 MiB per context, and the configuration can lower both. What happens at a cap is in `docs/spec/game.md`, section Memory caps: unreliable messages of that peer are dropped and its RO channels wait, while other peers go on.

A message outlives its peer and its session. `caligo_ctx_free` drops all that are left.

## Events

A context has one event queue. `caligo_poll` takes from its front.

| Kind | Value | `session` | `peer` | `msg` | `channel` | `code` | Live |
|---|---|---|---|---|---|---|---|
| `CALIGO_EVENT_BOOTSTRAPPED` | 1 | zero | zero | zero | zero | zero | day 1 |
| `CALIGO_EVENT_CREDENTIAL_READY` | 2 | op | zero | zero | zero | return code | M1a |
| `CALIGO_EVENT_SESSION_OPEN` | 3 | session | zero | session id or zero | zero | role | day 1 |
| `CALIGO_EVENT_TICKET_READY` | 4 | op | zero | ticket or zero | zero | return code | day 1 |
| `CALIGO_EVENT_PEER_JOINED` | 5 | session | peer | zero | zero | role | day 1 |
| `CALIGO_EVENT_PEER_LEFT` | 6 | session | peer | zero | zero | leave reason | day 1 |
| `CALIGO_EVENT_RECV` | 7 | session | peer | message | channel | zero | day 1 |
| `CALIGO_EVENT_RESPONSE` | 8 | op | zero | answer or zero | zero | return code | day 1 |
| `CALIGO_EVENT_HOST_CHANGED` | 9 | session | peer or zero | zero | zero | role | M2 |
| `CALIGO_EVENT_VERDICT` | 10 | session | peer | zero | zero | verdict | M2 |
| `CALIGO_EVENT_STATUS_CHANGED` | 11 | zero | zero | zero | zero | zero | day 1 |
| `CALIGO_EVENT_SESSION_CLOSED` | 12 | session | zero | zero | zero | close reason | day 1 |
| `CALIGO_EVENT_SDK_OBSOLETE` | 13 | zero | zero | zero | zero | zero | M1a |
| `CALIGO_EVENT_ERROR` | 14 | session or zero | peer or zero | zero | zero | return code | day 1 |

`len` is the length of the message when `msg` is not 0, and 0 otherwise. Kind 0 does not exist.

**What each kind says:**

- **BOOTSTRAPPED:** the context has a verified consensus. Raised once per context.
- **CREDENTIAL_READY:** the operation has ended. Code 0: the credential is in the store. UNAVAILABLE: admission refused or did not answer.
- **SESSION_OPEN:** the session works. On the host that means that the meeting relay has opened it. For a player it means that the meeting relay has accepted the join and, in a star, that the encrypted session with the host stands. `code` is this context's own role. On the host, `msg` is the 16-byte wire session id, for the lobby or the invitation. A player already has the id, so `msg` is 0.
- **TICKET_READY:** the operation has ended. Code 0: `msg` is the ticket, good for at most 10 minutes. CLOSED: there is no such session, or it has ended. WOULD_BLOCK: the session is full or a rate limit was hit. UNAVAILABLE: admission refused or did not answer.
- **PEER_JOINED:** the encrypted session with this peer stands, and `caligo_send` accepts its handle. `code` is the peer's role. In a star a player sees one peer, the host. In a mesh everyone sees everyone.
- **PEER_LEFT:** the peer is gone. The leave reason is 0 if its library said that it leaves, the kick reason (1 or more) on the host that kicked it, and CLOSED in every other case: its connection was lost, the meeting relay removed it for the host, the studio replaced it as host, or this context's library ended the session with it, after an error or in `caligo_vs_input`. A 0 does not always mean that the player has left the game: the peer's library sends the same when it ends the session with this context only, for one of these two reasons. In a mesh that peer can still be in the session with the others. If the peer that ends it is the host, this context gets SESSION_CLOSED with CLOSED instead. When the host of a mesh kicks a peer, the kicked player's library normally leaves by itself, so the other peers see 0. They see CLOSED if it does not and the meeting relay has to remove it.
- **RECV:** one message.
- **RESPONSE:** the request has ended. Code 0: `msg` is the backend's answer, at most `CALIGO_REQUEST_MAX` bytes; an empty answer has `msg` 0. UNAVAILABLE: admission or the backend refused or did not answer within 30 s. TOO_BIG: the answer was over the limit and was dropped.
- **HOST_CHANGED:** the session has a new host. `code` is `CALIGO_ROLE_HOST` and `peer` 0 if it is this context. Otherwise `code` is `CALIGO_ROLE_PLAYER` and `peer` is the new host. The old host's PEER_LEFT comes before it. In a star every pair is new, so PEER_JOINED follows for each, and only then does `caligo_send` accept the handle. In a mesh the other peers stay as they are.
- **VERDICT:** a dispute of a verified session was decided about `peer`. The codes are assigned when verified sessions ship.
- **STATUS_CHANGED:** something in `caligo_status` is different. The event does not carry the change; `caligo_status_get` does.
- **SESSION_CLOSED:** the session has ended, or never opened. The close reasons are below.
- **SDK_OBSOLETE:** the network has announced the end of this library's protocol version. It is advice, raised once per context. The library goes on working as long as relays speak its protocol. The studio should ship an update.
- **ERROR:** something failed that belongs to no operation and no single call. PANICKED: the context is poisoned. NO_MEMORY: there was no memory for a message from `peer`; an unreliable message is lost, and a reliable one is asked for again. UNAVAILABLE: no usable consensus has arrived for 60 s; the library keeps trying.

**Close reasons** in SESSION_CLOSED:

| Code | Meaning | What a game does |
|---|---|---|
| 0 | this context called `caligo_session_close` | nothing |
| 1 or more | the host kicked this player, with this reason | show it |
| INVALID_ARG | for a player: the ticket did not verify, was used before, belongs to another context, names a relay that the draw does not give, or was refused by the meeting relay. For a host: the session budget is over the network's maximum | a player asks for a new ticket once, then reports; a host reports |
| WOULD_BLOCK | admission or the meeting relay has reached a limit, such as host registrations per hour | try later |
| CLOSED | the host ended the session, the host removed this player and the number did not arrive, the studio replaced this host, the meeting relay cannot be reached, the connection was lost, no player was in a player-hosted session for 60 minutes (`docs/spec/hub.md`, section Budgets), or the ticket ran out before the join | a player asks for a new ticket or goes back to the lobby; a host opens a new session |
| NO_MEMORY | an allocation failed while the session was set up | try again |
| UNAVAILABLE | admission refused, did not answer or signed something wrong; neither E nor the backup E gave a circuit, also if only one of the two was left out because of a clash; or the session does not allow G1: its host is run by the studio, or the pool from which its meeting relay was drawn is not diverse | show it; never connect directly instead |
| POOL_TOO_SMALL | no pool of relays for E or for the meeting relay passes the caps | show it |
| CLASH | this context's E is too close to the host's E, in a mesh to the E of any other peer, or to the meeting relay, or from M1a in the family of the game's admission operator, and so is the backup E | show it. For the same session a new ticket gives the same result until one of these E changes or, in a mesh, until the other peer has left. A host opens a new session, which has another meeting relay |

**Codes for refusals.** `docs/spec/hub.md` names the reasons for which admission (ERROR) and the meeting relay (HUB_REFUSED) refuse a request, and says when the library repeats it or tries another way. A refusal that is final has this code, in TICKET_READY or in the SESSION_CLOSED of a session that has not opened:

| From | Reason | Player | Host |
|---|---|---|---|
| admission | LIMIT, BUSY | WOULD_BLOCK | WOULD_BLOCK |
| admission | NO_SLOT | WOULD_BLOCK | UNAVAILABLE |
| admission | NO_SESSION | CLOSED | UNAVAILABLE |
| admission | POOL_TOO_SMALL | UNAVAILABLE | POOL_TOO_SMALL |
| admission | BUDGET | UNAVAILABLE | INVALID_ARG |
| admission | any other, DRAWS_USED included, or no answer | UNAVAILABLE | UNAVAILABLE |
| meeting relay | CLASH | CLASH | CLASH |
| meeting relay | RATE, LIMIT | WOULD_BLOCK | WOULD_BLOCK |
| meeting relay | NO_HUB, SLOT, STALE, EXPIRED, SPENT | CLOSED | CLOSED |
| meeting relay | BUDGET | INVALID_ARG | INVALID_ARG |
| meeting relay | BAD_REQUEST, UNKNOWN_STUDIO, WRONG_RELAY, BAD_SIGNATURE, BAD_BINDING, MISMATCH, COUNTER, NOT_SUPPORTED | INVALID_ARG | UNAVAILABLE |
| meeting relay | an unknown reason, an answer that does not verify, or no answer | CLOSED | CLOSED |

FULL is not in the table, because it is never final: the host asks admission for the next draw, and after the last one the reason is DRAWS_USED. A ticket that fails the library's own check gives INVALID_ARG, and a registration that fails it gives UNAVAILABLE, both except for G1 and POOL_TOO_SMALL as above. If a player's encrypted session with the host of a star does not come about, the code is CLOSED. A session that was open ends with fewer codes: 0, a kick reason, CLOSED or CLASH.

**Order.**

1. For one session: SESSION_OPEN comes first and SESSION_CLOSED last. A session that fails before it opens has only SESSION_CLOSED.
2. For one peer: PEER_JOINED, then its RECV events, then PEER_LEFT. When a session closes, no PEER_LEFT is raised for the peers that were still there.
3. RECV events of one RO or US channel of one peer have the order in which they were sent.
4. Every accepted operation has exactly one closing event: CREDENTIAL_READY, TICKET_READY or RESPONSE. Every accepted session has exactly one SESSION_CLOSED. The exceptions are a context that is freed or poisoned first.

**The queue has a limit without losing events.**

- Messages are limited by the memory caps.
- An operation counts as pending until its event has been polled and its message has been read or released. At most `CALIGO_OPS_MAX` are pending.
- A session counts as live, for `CALIGO_SESSIONS_MAX`, until its SESSION_CLOSED has been polled and the host's session id has been read or released. For every other function it is live until it ends.
- A new peer in a slot is not reported before the PEER_LEFT of that slot's last peer has been polled.
- At most one STATUS_CHANGED, one HOST_CHANGED per session and one ERROR per code wait in the queue. A newer one replaces the waiting one.

**Unknown kinds.** A context raises only kinds of the ABI version that its configuration names, so an old game on a newer library sees no kind it does not know.

## Status flags

`caligo_status.flags` tells the player what the protection is worth at this moment. Games should show the flags. The wording column is the text Caligo recommends. A change of any field raises STATUS_CHANGED.

| Name | Bit | Set when | Wording | Live |
|---|---|---|---|---|
| `CALIGO_STATUS_LINKED_MODE` | 0 | the studio record chooses linked mode | "This studio links your play to your account." | M1a |
| `CALIGO_STATUS_CALIGO_CLEAN` | 1 | the studio record carries the Caligo-clean declaration | "The studio declares that this game sends nothing outside Caligo, apart from the platform calls it lists." | M1a |
| `CALIGO_STATUS_CLEAN_LINT_PASSED` | 2 | the build passed the editor's lint for that declaration | "The build check for this declaration passed." | M1a |
| `CALIGO_STATUS_NOT_REPRODUCED` | 3 | no independent rebuild has reproduced this platform's library | "Nobody has independently rebuilt this version yet." | day 1 |
| `CALIGO_STATUS_CONCENTRATED` | 4 | `path.md`, section Status conditions | "Few independent operators run the relays in your region." | day 1 |
| `CALIGO_STATUS_REGION_FALLBACK` | 5 | `path.md`, section Status conditions | "Your region has too few relays, so another region is used. Expect more delay." | day 1 |
| `CALIGO_STATUS_G1_AVAILABLE` | 6 | `path.md`, section Status conditions | none, it tells the game that it may offer the choice | day 1 |
| `CALIGO_STATUS_G1_ACTIVE` | 7 | this context uses lane G1 | "The meeting relay sees your IP address. A studio that runs this game's servers can choose that relay." | day 1 |
| `CALIGO_STATUS_SYSTEM_CALIGOD` | 8 | the library uses the system's caligod instead of its own network code | "Caligo runs as a system service. The game does not control it." | M2 |
| `CALIGO_STATUS_E_UNREACHABLE` | 9 | `path.md`, section Status conditions | "Your entry relay cannot be reached. Trying again." | day 1 |
| `CALIGO_STATUS_BLIND_WEAKENED` | 10 | the game sent an ACCOUNT request while a session was open or within 60 s of a join | "This game can link your account to this session." | M1a |
| `CALIGO_STATUS_CLOUD_ADMISSION` | 11 | the studio record names another party as admission operator | "Atmosphere runs this game's admission service and could read peer sessions." | Cloud alpha |
| `CALIGO_STATUS_CLOUD_SERVER` | 12 | that party also runs the server of an open session | "Atmosphere runs this server and its admission, and can choose your meeting relay." | Cloud alpha |
| `CALIGO_STATUS_DEVELOPMENT` | 13 | the game is a free-tier App of the Cloud | "Development build of a game on the free tier." | Cloud alpha |
| `CALIGO_STATUS_ROTATING_PSEUDONYM` | 14 | the studio record chooses pseudonyms that change every period | "The studio's name for you changes every 30 days." | M1a |
| `CALIGO_STATUS_CLOCK_SKEW` | 15 | this machine's clock is behind the newest signed time of the network | "Your computer's clock is wrong." | M1a |

Bits 16 to 31 are 0 in ABI 1.0. A later minor version may assign them, and a game ignores bits it does not know.

**A flag that is 0 because it is not live says nothing.** On day 1 a clear LINKED_MODE bit does not mean that a game uses blind mode, and a clear CLOCK_SKEW bit does not mean that the clock is right. A game shows a day-1 context's flags only for the rows marked day 1.

The library reports the status to the game and to nobody else.

## Configuration

Two calls take a configuration: `caligo_ctx_new` and `caligo_host_open`. Both take a TLV blob as `docs/spec/wire.md`, section TLV, describes it: a version byte 1, then items in ascending type order, all integers big-endian. The limit is `CALIGO_CONFIG_MAX` bytes. The type numbers and values are defined here. The two blobs use different numbers, so passing one in place of the other fails with INVALID_ARG.

An item with a type the library does not know, a value of the wrong size or a value outside its range refuses the whole blob, except that unknown types with bit 15 set are skipped. A later minor version sets bit 15 on a new type when an older library may ignore it.

**Value kinds:** `u8`, `u16` and `u32` are big-endian integers of that width. `bytes[n]` is exactly n bytes, and `bytes` is any bytes. `ascii` is printable ASCII. `path` is an absolute path of the platform in UTF-8 without a zero byte. `channel list` is 2 bytes per channel. The bounds are values for integers, lengths in bytes for `bytes`, `ascii` and `path`, and entries for the list.

**Context configuration:**

| Name | Type | Value | Minimum | Maximum | Default | Required |
|---|---|---|---|---|---|---|
| `CALIGO_CFG_ABI_VERSION` | 1 | `u32` | | | | yes |
| `CALIGO_CFG_STUDIO_PRIMARY` | 2 | `bytes[32]` | | | | yes |
| `CALIGO_CFG_STUDIO_RECOVERY` | 3 | `bytes[32]` | | | | yes |
| `CALIGO_CFG_GAME_ID` | 4 | `bytes[16]` | | | | yes |
| `CALIGO_CFG_TICK_RATE` | 5 | `u16` | 1 | 240 | 60 | no |
| `CALIGO_CFG_CELLS_PER_TICK` | 6 | `u8` | 1 | 8 | 1 | no |
| `CALIGO_CFG_CHANNELS` | 7 | `channel list` | 1 | 16 | 01 00 02 00 03 01 | no |
| `CALIGO_CFG_GENRE` | 8 | `u8` | 0 | 9 | 0 | no |
| `CALIGO_CFG_LANE` | 9 | `u8` | 1 | 2 | 2 | no |
| `CALIGO_CFG_TRUST_PROFILE` | 10 | `u8` | 1 | 3 | 1 | no |
| `CALIGO_CFG_TIME_ZONE` | 11 | `ascii` | 1 | 64 | none | no |
| `CALIGO_CFG_PEER_MEMORY` | 12 | `u32` | 1114112 | 2097152 | 2097152 | no |
| `CALIGO_CFG_CONTEXT_MEMORY` | 13 | `u32` | 1114112 | 8388608 | 8388608 | no |
| `CALIGO_CFG_STATE_DIR` | 14 | `path` | 1 | 1024 | by platform | sometimes |
| `CALIGO_CFG_NETWORK` | 15 | `u8` | 1 | 3 | 1 | no |
| `CALIGO_CFG_NETWORK_PATH` | 16 | `path` | 1 | 1024 | none | sometimes |
| `CALIGO_CFG_REGION_CLASS` | 17 | `u8` | 1 | 12 | none | no |

- **ABI_VERSION:** the `CALIGO_ABI_VERSION` of the header or binding that the caller was built with, never the value of `caligo_abi_version()`.
- **STUDIO_PRIMARY, STUDIO_RECOVERY:** the identity fingerprints of the studio's two identity keys. The game build pins them. They must differ. On day 1 only the primary is used, because recovery keys come with M1a.
- **GAME_ID:** the game id of the studio record.
- **TICK_RATE:** ticks per second. **CELLS_PER_TICK:** the cells that 95 of 100 ticks to one peer need. Together with the capacity they make the budget that the meeting relay enforces for a hosted session. All builds that play together use the same values.
- **CHANNELS:** one entry per channel, in the order of the channel numbers, starting with channel 0. An entry is a type byte (`CALIGO_CHANNEL_RO`, `US` or `U`) and a flag byte. The only flag is `CALIGO_CHANNEL_REDUNDANT`, allowed on US and U. The default is channel 0 RO, channel 1 US and channel 2 U with the flag. The list holds for every session of the context. Peers whose types differ cannot connect to each other (`docs/spec/game.md`). The flag has no effect before datagram circuits ship.
- **GENRE:** the preset for the choice of the meeting relay. On day 1 it is checked and has no effect.
- **LANE:** the player's choice, G2 unless the player asked for G1. A game shows the text of G1_ACTIVE before it offers G1. If G1 is not possible, `caligo_host_open` returns UNAVAILABLE, and a join ends in SESSION_CLOSED with UNAVAILABLE. Whether the pool is diverse is known only after BOOTSTRAPPED: until then G1_AVAILABLE is 0, and both calls return NOT_BOOTSTRAPPED. The library never changes the lane by itself.
- **TRUST_PROFILE:** `standard` is the only one on day 1. The others give UNAVAILABLE.
- **TIME_ZONE:** the IANA name of the system's time zone, such as `Europe/Paris`, with the characters A to Z, a to z, 0 to 9, `_`, `+`, `-` and `/`. From M1a it gives the region class if REGION_CLASS is not set. On day 1 it is checked and has no effect. It never leaves the machine.
- **PEER_MEMORY, CONTEXT_MEMORY:** the caps for received data. They can only be lowered. The minimum leaves room for one message of 1 MiB. CONTEXT_MEMORY must not be below PEER_MEMORY.
- **STATE_DIR:** the folder of the SDK store, below.
- **NETWORK:** public, test or loopback. A release build refuses test and loopback with UNAVAILABLE. Only a crate feature of `caligo-ffi`, which a release never sets, builds a library that accepts them. A build without a public network root refuses public the same way; on day 1 that is every build.
- **NETWORK_PATH:** the folder with the network root and the fallback list of a test network (`docs/spec/dir.md`). Required with test, not allowed otherwise.
- **REGION_CLASS:** the region class that the user set, by the numbers of `docs/spec/path.md`, section Region class. On day 1 it is the only source of the class: without it, `caligo_host_open` and `caligo_join` return UNAVAILABLE on a network. From M1a the time zone fills in for it. Loopback does not need it.

**Host configuration:**

| Name | Type | Value | Minimum | Maximum | Default | Required |
|---|---|---|---|---|---|---|
| `CALIGO_HOST_CAPACITY` | 257 | `u8` | 2 | 64 | | yes |
| `CALIGO_HOST_MODE` | 258 | `u8` | 1 | 2 | 1 | no |
| `CALIGO_HOST_KIND` | 259 | `u8` | 1 | 2 | 1 | no |
| `CALIGO_HOST_LOBBY` | 260 | `bytes` | 0 | 1024 | empty | no |

- **CAPACITY:** peers in the session with the host counted. At most 16 when a player hosts, 64 on a studio host, and 8 in a mesh.
- **MODE:** star or mesh.
- **KIND:** player or studio. A host that the studio runs must say so, because players' lanes depend on it.
- **LOBBY:** bytes for the studio's lobby list. The admission service can read them, and so can everyone who sees the lobby. They must not name a player.

**Example.** A context configuration for a test build on loopback, with ABI version 1, a primary fingerprint of 32 bytes `11`, a recovery fingerprint of 32 bytes `22`, a game id of 16 bytes `33` and a tick rate of 30, is these 112 bytes:

```text
01
0001 0004 00000001
0002 0020 1111111111111111111111111111111111111111111111111111111111111111
0003 0020 2222222222222222222222222222222222222222222222222222222222222222
0004 0010 33333333333333333333333333333333
0005 0002 001e
000f 0001 03
```

The Rust crate, the C# package and the C++ layer have builders for both blobs. The library reads no text format.

**The SDK store.** It holds the device's master secret, the guard and E state and the credentials. Its files are not part of the ABI.

| Platform | Folder without STATE_DIR |
|---|---|
| Linux | `$XDG_STATE_HOME/caligo/sdk`, or `.local/state/caligo/sdk` in the home folder if the variable is not set |
| Windows | `%LOCALAPPDATA%\Caligo\sdk` |
| macOS | `Library/Application Support/Caligo/sdk` in the home folder |
| Android | none: STATE_DIR is required, and the engine glue passes a folder inside `Context.getNoBackupFilesDir()` |

- The library creates the folder with mode 0700 and each file with mode 0600, or with access for the user only on Windows. If the files that are there allow more, `caligo_ctx_new` returns UNAVAILABLE.
- On a desktop all games of a user share one store, and contexts of several processes can use it at the same time.
- With a test network STATE_DIR is required, so that test state never mixes with the real store. With loopback it is optional, and without it nothing is written to disk.
- A game must never put STATE_DIR under a folder that is synchronised or backed up, such as Unity's `persistentDataPath` or a cloud-save folder. A copied store is a copied identity.

**Loopback.** It connects contexts of one process that have the same primary fingerprint and game id, without a socket. BOOTSTRAPPED comes at once, the library plays the admission service itself, and `caligo_request` returns the bytes it was given. Sessions, channels, limits, caps and codes are the same as on a network. It exists for tests of games and bindings and protects nothing.

## Threading

- **Every function may be called from any thread,** also at the same time. The library does its own locking and holds a lock only for the time of a copy or a lookup.
- **No function waits for the network.** Three can take longer than a frame: `caligo_ctx_new` and `caligo_ctx_free`, which start and stop threads and use the store, and `caligo_verify_package`, which reads files. `caligo_ctx_new` can wait for up to 1 s for the lock of the store.
- **No callbacks.** The library never calls into the game. Results come through `caligo_poll`.
- **Two threads per context.** `caligo-io` runs sockets, timers and packets, and `caligo-crypto` runs handshakes and slow signature checks, so a signature check never delays a tick (`docs/spec/io.md`, section Threads). The library starts no other threads, and none before the first `caligo_ctx_new`.
- **Several contexts** in one process are independent. They share only the store and, on loopback, each other.
- **Sending.** `caligo_send` copies the message into the send queue of the context and wakes `caligo-io`. The limits of the queue are below.
- **Sleeping.** A game that polls every frame needs nothing else. A program that sleeps waits on the wakeup handle, then polls until a poll returns fewer events than it had room for. The handle can be ready although no event waits, so a poll that returns 0 is normal.
- **fork.** A context does not survive `fork`. The child must not call the library with a context of its parent, and should do nothing but `exec` or `_exit`.
- **Unloading.** The library may be unloaded only after every context has been freed.

**The send queue has limits for each peer,** so a peer that does not acknowledge cannot stop the messages to the others. Each message is charged to the peer it goes to, with its length plus `CALIGO_MESSAGE_CHARGE`. A new message is accepted if all of this holds with it included:

1. The charge of its peer is at most `CALIGO_SEND_PEER_MAX`. That is room for one RO message of 1 MiB and 65,472 bytes more.
2. The parts of the peers' charges that lie above `CALIGO_SEND_PEER_SHARE` add up to at most `CALIGO_SEND_SHARED_MAX`, over all peers of the context.
3. The charges of all peers of the context add up to at most `CALIGO_SEND_QUEUE_MAX`.

Otherwise the call returns WOULD_BLOCK, and nothing changes for any peer.

`CALIGO_SEND_QUEUE_MAX` is `CALIGO_SEND_SHARED_MAX` plus 64 times `CALIGO_SEND_PEER_SHARE`. So while a context has at most 64 peers, a message that keeps the charge of its peer within `CALIGO_SEND_PEER_SHARE` is always accepted, whatever is queued for the others. If small messages to a peer get WOULD_BLOCK, that peer itself is behind, and the call has named it. A large message can also be refused because others use the shared part. With more than 64 peers, in several sessions, condition 3 can refuse a small message too.

A message leaves the queue, and its whole charge ends:

- US and U: when it has been handed to the circuit, or dropped because it waited too long (`docs/spec/game.md`, section Channels).
- RO: when the peer has acknowledged all of it. Until then it stays, however long that takes.
- Every type: when the peer has left or was kicked, when the session has ended, and when `caligo_session_close` is called.

What the library sends for itself, such as ACK and PING frames, is not charged, so a full queue does not stop it. The inputs and checkpoints of a verified session are not in this queue either; `caligo_vs_input` gives their limit.

**A peer that stays behind.** The library does not remove a peer that answers but does not acknowledge. The host decides that, with `caligo_kick`. There is one exception, in verified sessions (M2): `caligo_vs_input` ends the session with a peer that lacks more inputs than its limit allows. WOULD_BLOCK alone is not a reason: RO messages also wait while a peer connects again, and if all peers are behind, it is more likely the host's own connection that was lost. A host should remove a peer only if small messages to it have been refused for longer than the meeting relay keeps the slot of a lost player (`docs/spec/hub.md`, section Loss of M), while other peers accept theirs. A large RO message also keeps its peer behind until all of it has arrived. With a small budget 1 MiB takes about 20 s (`docs/spec/game.md`, section Channels), so a host that has sent one waits that much longer.

**Deadlines count time in suspend.** Tickets, sessions and credentials expire on a clock that goes on while the machine sleeps (`docs/spec/io.md`, section Timers). A headset that wakes up after an hour therefore holds no ticket that it believes to be good:

- A ticket is checked against that clock when `caligo_join` uses it, and again before each attempt on the network until the meeting relay has accepted the join. A ticket that expires before that ends in SESSION_CLOSED with CLOSED. After that its expiry no longer matters: a session can run for hours on a ticket of 10 minutes.
- If a circuit of an open session is lost, the library connects to the same meeting relay again by itself, as `docs/spec/hub.md`, section Loss of M, describes. A player sends the same ticket and a host the same registration, and the library does not check the expiry again. Meanwhile the session stays live, and the loss itself raises no event. RO messages wait, and US and U messages can be lost. In a verified session (M2) the other peers can give up the lost one sooner than `hub.md` does, by the limit of `caligo_vs_input`: inputs of 455 bytes at 240 ticks per second reach it after 8.9 s. The limit covers the 16 s that `hub.md` allows for the return if a peer's inputs take at most 69,632 bytes per second, each counted with `CALIGO_MESSAGE_CHARGE`. If no attempt succeeds in the time that `hub.md` gives, the session raises SESSION_CLOSED with CLOSED. If E and the backup E are both out because of a conflict, the code is CLASH, as in the table of close reasons. These are the reasons 2 to 4 of `docs/spec/path.md`, section Game guard E. Reasons 2 and 3 need no answer of the meeting relay. A CLASH answer, reason 4, counts for as long as `hub.md`, section CLASH, says.
- After a long sleep the meeting relay has usually given the place away. The library tries the same way, and the session then raises SESSION_CLOSED with CLOSED some seconds after the machine wakes up.
- After SESSION_CLOSED the library does not join again by itself. The game asks for a new ticket, for which the library makes new session keys. The library never falls back to a direct connection.
- Retry delays and network timers stop during suspend and go on afterwards.

## Safety

**Panics never cross the boundary.**

- Every exported function catches a panic in its own body. A function that returns `int32_t` returns PANICKED. `caligo_ctx_free` returns as usual, and `caligo_abi_version` returns its constant.
- Both threads run their loops inside such a catch as well. A panic there stops both threads and poisons the context, sets the ERROR event with the code PANICKED and makes the wakeup handle ready. The game learns it at its next poll instead of freezing.
- The library must be built with unwinding panics. A build with `panic = "abort"` does not compile.

**A poisoned context** has stopped for good, because its state can no longer be trusted. A panic in an exported call with that context poisons it too.

| Call | On a poisoned context |
|---|---|
| `caligo_poll`, the first with valid arguments | returns 1 and writes one ERROR event with code PANICKED; the events that were waiting are lost |
| `caligo_poll`, after that | PANICKED |
| `caligo_last_error` | works |
| `caligo_ctx_free` | works |
| every other function with a context | PANICKED |

Other contexts are not affected. The game frees the poisoned context and creates a new one. Its sessions are over, and it needs new tickets.

**Memory.**

- No Rust type crosses the boundary: only the integers, the double, the pointers and the three structs of this file.
- The library frees nothing that the caller allocated, and the caller frees nothing of the library's.
- Lengths are checked before a buffer is read. The library cannot check that a non-NULL pointer is valid and that `cap` or `len` is true. A wrong pointer or length is undefined behaviour in the caller, as in any C interface. Tokens and handles are checked, so a stale one is safe.
- Memory that peers can make the library use is limited by the caps for received data, by the limits of the send queue and by the limit for the kept inputs of a verified session, and is requested in a way that can fail. A failure drops that message or returns NO_MEMORY, and never ends the game's process.

**Secrets.**

- The master secret and the session keys never leave the library. They are wiped when they are no longer needed.
- Every secret is drawn from the operating system's random source at the moment it is needed. The library keeps no pool of its own, so a restored or cloned virtual machine does not repeat values once its kernel has reseeded.
- The library writes no log. The last error text holds no identifying data.
- Tickets are secrets of the player for as long as they are valid. A game does not log or publish them. The wire session id is meant to be shared with the players who may join.

**The binding checks the version.** The C# and C++ layers call `caligo_abi_version` when they load the library and refuse to run if it does not fit. The configuration carries the version a second time, so a caller that skips the first check still fails cleanly in `caligo_ctx_new`.

## Compatibility

- Within major version 1, minor versions only add: functions, constants, event kinds, status flags, return codes and TLV types. Nothing is removed, renumbered or given a new meaning, and the three structs stay as they are.
- Reserved fields and bits are 0 when the library writes them. A caller ignores them.
- A binding built for ABI 1.n runs with every library 1.m where m is at least n.
- A part that becomes live is not an ABI change. The version stays the same, and calls that returned UNAVAILABLE start to work.

## Manifest

`docs/sdk/abi-v1.toml` holds this ABI for programs. It is TOML 1.0 and has no comments. Unknown keys and tables are an error, so that a reader cannot miss a part. The order of the entries is the order in the header.

Top level: `manifest` is the version of this format, 1. `abi` is the ABI version as "major.minor".

Each kind of entry is an array of tables:

| Table | Keys |
|---|---|
| `[[constant]]` | `name`, `type` (a C type), `value` (an integer), `since` |
| `[[struct]]` | `name`, `size` and `align` in bytes, `since`, `fields`: a list of tables with `name`, `type`, `offset` and `size`, in layout order |
| `[[return_code]]` | `name`, `value`, `since` |
| `[[event]]` | `name`, `value`, `since`, `live`, and what `session`, `peer`, `msg`, `channel` and `code` hold, in the words of the table in section Events |
| `[[status_flag]]` | `name`, `bit`, `since`, `live` |
| `[[tlv]]` | `blob` ("context" or "host"), `name`, `type` (the number), `value` (a value kind), `min` and `max` (left out where there are none), `default` (text, left out where the item is required), `required` ("yes", "no" or "sometimes"), `since` |
| `[[function]]` | `name`, `returns` (a C type), `params`: a list of tables with `name` and `type`, in order; `codes`, `since`, `live` |

- **Types** are written as in C, without the parameter name. An array size stands at the end of the type: `const uint8_t[16]` with the name `session_id` is the C parameter `const uint8_t session_id[16]`. A pointer star is part of the type.
- **`codes`** lists every code the function can return, without the prefix: "OK" is `CALIGO_OK`, any other is `CALIGO_ERR_` plus the name. "COUNT" stands for a count of 0 or more. An empty list means that the function returns no code.
- **`since`** is the ABI version that added the entry, as "major.minor". Every entry of every table has it, so a program can check that a minor version only adds. **`live`** is the milestone from which it works: "day 1", "M1a", "M1b", "M2" or "Cloud alpha". For a function it is the first milestone at which it can do its work on a network. `live` does not change the header or the binding.
- **In the header,** constants of type `uint8_t`, `int32_t`, `uint32_t` and `size_t`, the return codes, the event kinds (`uint32_t`), the status flags (`uint32_t`, the value 1 shifted left by `bit`) and the TLV types (`uint16_t`) are all `#define`s with the entry's name.
- **The opaque type** `caligo_ctx` is declared in the header and has no entry, because it has no layout.
