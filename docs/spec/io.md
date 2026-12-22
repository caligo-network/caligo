# The I/O loop

This file is the contract of the crate `caligo-io`: the loop that moves datagrams, runs timers and wakes up for other threads, and the mock clock and mock network that replace the socket and the clock in tests. The relay, the directory authority, caligod and the SDK all run this one loop. There is no async runtime.

Other files own what the loop carries:

| Subject | File |
|---|---|
| TLS, the transport profile, limits per link kind, LINK_AUTH, order on the link stream, link time limit, certificate rotation | `link.md` |
| The bytes of link messages, cells and close codes | `wire.md` |
| ACK_FREQUENCY values and the tail probe of game links | `game.md`, section Game links |
| Which relay to connect to | `path.md` |
| Connection-rate and connection-count limits of a relay | the relay's own code, through `Handler::on_incoming` |
| What the C ABI promises about threads and the handle a game waits on | `docs/sdk/c-abi.md` |

"Must" is a requirement on the implementation. Constants are part of the contract unless the text says that they can be tuned.

## Structure

The crate has a core without I/O and two drivers for it.

- `Node<H>` holds the quinn-proto endpoint, the links, the timers and one application handler `H`. It never opens a socket, never reads a clock and never blocks. Time and datagrams are arguments.
- `run` drives one `Node` with a real UDP socket, the system clocks and `poll`.
- `SimNet` drives any number of `Node`s in one thread with virtual time and a simulated network.

An application writes one `Handler` and gets both drivers. A handler that reads a clock, sleeps, blocks or opens a UDP socket itself is a bug, because it would behave differently under the mock clock.

```rust
pub struct NodeConfig {
    pub identity: Option<caligo_tls::LinkIdentity>,
    pub accept: bool,
    pub accept_game: bool,
    pub relay_limits: caligo_tls::RelayLimits,
    pub seed: Option<[u8; 32]>,
}

impl<H: Handler> Node<H> {
    pub fn new(config: NodeConfig, handler: H) -> Result<Self, IoError>;
    pub fn start(&mut self, now: Now);
    pub fn handle_datagram(&mut self, now: Now, meta: DatagramMeta, data: &[u8]);
    pub fn handle_timeout(&mut self, now: Now);
    pub fn handle_wakeup(&mut self, now: Now);
    pub fn next_deadline(&self, now: Now) -> Option<Duration>;
    pub fn poll_transmit(&mut self, now: Now, max_segments: usize, buf: &mut Vec<u8>) -> Option<Transmit>;
    pub fn stopped(&self) -> bool;
    pub fn handler(&self) -> &H;
    pub fn into_handler(self) -> H;
}

pub struct DatagramMeta {
    pub from: SocketAddr,
    pub local_ip: Option<IpAddr>,
    pub ecn: Option<EcnCodepoint>,
}

pub struct Transmit {
    pub to: SocketAddr,
    pub src_ip: Option<IpAddr>,
    pub ecn: Option<EcnCodepoint>,
    pub len: usize,
    pub segment_size: Option<usize>,
}
```

- `identity` is `None` for a client. A client node never accepts a link, and never sends LINK_AUTH. A relay or an authority has an identity, which signs LINK_AUTH; its type and its rotation are in `link.md`.
- `accept: true` without an identity is refused with `IoError::Config`.
- `accept_game` asks for the game-link ACK settings on accepted links, and `LinkTarget::game` on links this node opens. `game.md` says who sets them. They are fixed when a link starts, because quinn-proto 0.11.19 takes the ACK_FREQUENCY request with the transport configuration of the connection.
- `relay_limits` holds the relay-link limits that come from consensus parameters: at start those of the stored consensus or the defaults, later what `Io::set_relay_limits` sets. The limits of every other link kind are constants in `link.md`.
- `seed` seeds quinn-proto's own random generator (`EndpointConfig::rng_seed`). It is `None` outside tests. Keys always come from the operating system.

## Handler

```rust
pub trait Handler: 'static {
    type Done: Send + 'static;

    fn on_start(&mut self, io: &mut Io<'_, Self::Done>) {}
    fn on_incoming(&mut self, io: &mut Io<'_, Self::Done>, from: Address) -> Admission {
        Admission::Accept
    }
    fn on_link(&mut self, io: &mut Io<'_, Self::Done>, link: LinkId, event: LinkEvent);
    fn on_timer(&mut self, io: &mut Io<'_, Self::Done>, timer: TimerId) {}
    fn on_wakeup(&mut self, io: &mut Io<'_, Self::Done>) {}
    fn on_source(&mut self, io: &mut Io<'_, Self::Done>, source: SourceId, ready: Ready) {}
    fn on_done(&mut self, io: &mut Io<'_, Self::Done>, done: Self::Done) {}
}

pub enum Admission {
    Accept,
    Retry,
    Refuse,
    Ignore,
}

pub enum LinkEvent {
    Up { peer: Option<RelayId> },
    NetInfo { unix: UnixTime, observed: Address },
    StreamOpened { stream: StreamId },
    StreamsAvailable,
    Readable { stream: StreamId },
    Writable { stream: StreamId },
    Finished { stream: StreamId },
    Stopped { stream: StreamId, code: u32 },
    Closed { reason: CloseReason },
}

pub enum CloseReason {
    Local,
    Peer { code: u32 },
    Refused,
    TimedOut,
    Identity,
    Clock { peer: UnixTime },
    Transport,
}
```

`RelayId` and `Address` are the redacting types of `wire.md`, section Redacting types; `caligo-tls` re-exports them, because this crate does not depend on `caligo-wire` itself. Plain socket addresses appear only between `Node` and its driver, and no type that holds one implements `Debug` or `Display`. `LinkId`, `StreamId`, `TimerId` and `SourceId` are opaque `Copy` types with `Eq`, `Ord` and `Hash`. A `LinkId`, `TimerId` or `SourceId` is never reused within a node.

Rules for events:

1. `Up` is the first event of a link that comes up, and it comes once. Before it the loop has completed the TLS handshake and the exchange on the link stream that `link.md` requires. `peer` is the identity that LINK_AUTH proved: always `Some` on a link this node opened, `Some` on an accepted link from a relay, `None` on an accepted link from a client.
2. No stream event comes before `Up`, and `Io::open_stream` and `Io::write` fail with `NotUp` before it. Streams that a peer opens early stay inside quinn-proto, unread. This is the gate that the tests `no_stream_before_link_auth` and `no_payload_before_auth` check.
3. The loop runs the link stream itself. A handler never sees its `StreamId`, and gets the content of a relay's NETINFO as `NetInfo`. A NETINFO from a client carries nothing and raises no event.
4. A link that fails before `Up` raises `Closed` only. `Identity` means that LINK_AUTH did not prove the expected fingerprint. `Clock` means that it did, except that the certificate is not valid by this node's clock; `peer` is the timestamp of the LINK_AUTH, for the report that `link.md`, section Checks, asks of a client. `Refused` means that the QUIC connection was refused with CONNECTION_REFUSED. Nothing proves who sent that. How a client counts each of these and when it tries again is in `path.md`, section Guards; it never gives up the expected fingerprint.
5. `Closed` is the last event of a link. Every stream of the link is gone, and every call with its id returns `UnknownLink`.
6. `Readable` and `Writable` are edges. After `Readable` the handler reads until `Blocked` or the end of the stream. After a `write` that took fewer bytes than offered, one `Writable` follows when there is room again.
7. A handler that does not read a stream stops its flow-control window from growing. That is the back pressure of the loop; it buffers nothing on top of quinn-proto.
8. The loop calls `on_incoming` for a new connection at once, before any handshake work, so quinn-proto's own limit on undecided connections, past which it drops them without an answer, is never reached. `Refuse` answers with CONNECTION_REFUSED, and the initiator gets `Refused`. `Ignore` answers nothing, so the relay looks dead to the initiator. A relay that is over a limit for connections, or is stopping, returns `Refuse` and never `Ignore`, and it does not accept a connection only to close it: clients replace a guard that seems dead, and not one that refuses.
9. Calls on `Io` never call back into the handler. The events they cause come after the handler returns, in the same pass.

## Calls

```rust
impl<D: Send + 'static> Io<'_, D> {
    pub fn now(&self) -> Now;
    pub fn waker(&self) -> Waker;

    pub fn connect(&mut self, target: LinkTarget) -> Result<LinkId, IoError>;
    pub fn close(&mut self, link: LinkId, code: u32);
    pub fn link_stats(&self, link: LinkId) -> Option<LinkStats>;
    pub fn set_relay_limits(&mut self, limits: caligo_tls::RelayLimits);

    pub fn open_stream(&mut self, link: LinkId) -> Result<StreamId, IoError>;
    pub fn read(&mut self, link: LinkId, stream: StreamId, buf: &mut [u8]) -> Result<usize, IoError>;
    pub fn write(&mut self, link: LinkId, stream: StreamId, data: &[u8]) -> Result<usize, IoError>;
    pub fn finish(&mut self, link: LinkId, stream: StreamId) -> Result<(), IoError>;
    pub fn reset(&mut self, link: LinkId, stream: StreamId, code: u32);
    pub fn set_priority(&mut self, link: LinkId, stream: StreamId, priority: i32);

    pub fn set_timer(&mut self, at: Deadline) -> TimerId;
    pub fn cancel_timer(&mut self, timer: TimerId);

    pub fn watch(&mut self, source: Arc<dyn Source>, interest: Interest) -> Result<SourceId, IoError>;
    pub fn set_interest(&mut self, source: SourceId, interest: Interest);
    pub fn unwatch(&mut self, source: SourceId);

    pub fn offload(&mut self, job: Box<dyn FnOnce() -> D + Send>) -> Result<(), IoError>;
    pub fn offload_blocking(&mut self, job: Box<dyn FnOnce() -> D + Send>) -> Result<(), IoError>;

    pub fn stop(&mut self);
}

#[cfg(unix)]
pub trait Source: std::os::fd::AsFd + Send + Sync {}
#[cfg(windows)]
pub trait Source: std::os::windows::io::AsSocket + Send + Sync {}

#[cfg(unix)]
impl<T: std::os::fd::AsFd + Send + Sync> Source for T {}
#[cfg(windows)]
impl<T: std::os::windows::io::AsSocket + Send + Sync> Source for T {}

pub struct LinkTarget {
    pub addr: Address,
    pub identity: RelayId,
    pub kind: LinkKind,
    pub game: bool,
}

pub enum LinkKind {
    Client,
    Sdk,
    Relay,
}

pub struct LinkStats {
    pub rtt: Duration,
    pub min_rtt: Duration,
    pub sent_packets: u64,
    pub lost_packets: u64,
    pub mtu: u16,
}

pub struct Interest {
    pub read: bool,
    pub write: bool,
}

pub struct Ready {
    pub read: bool,
    pub write: bool,
    pub hangup: bool,
}

pub enum IoError {
    Os(std::io::Error),
    Config,
    UnknownLink,
    UnknownStream,
    NotUp,
    LimitReached,
    Blocked,
    Finished,
    Reset { code: u32 },
    Busy,
    Unsupported,
    WorkerPanicked,
}
```

- `connect` needs an address with a port, or it returns `Config`. It always takes the fingerprint that the peer must prove. There is no way to open a link to an unidentified peer.
- `LinkKind` picks the limits of `link.md`. What a client advertises in its first flight does not depend on it.
- `open_stream` opens a bidirectional stream and returns `LimitReached` at the smaller of the peer's limit and this node's limit for the link kind; `StreamsAvailable` follows when a stream can be opened again.
- `read` returns `Ok(0)` for a non-empty buffer only at the end of the stream, `Blocked` when nothing has arrived yet, and `Reset` when the peer reset the stream.
- `write` returns how many bytes it took and `Blocked` when it took none.
- `reset` resets the sending side and asks the peer to stop sending, both with the same code.
- `close` and `reset` on an id that is already gone do nothing. The codes are those of `wire.md`.
- `set_priority` is quinn-proto's stream priority: a higher value is sent first, and streams of equal priority take turns.
- `link_stats` is for path decisions inside the process. Nothing in it goes to a log or on the wire.
- `set_relay_limits` replaces the `relay_limits` of `NodeConfig` while the node runs. A relay calls it with the parameters of each consensus it accepts, also the first, which it fetches over this same loop. `link.md`, section Limits per link kind, gives the ranges and says when a new value holds: a higher one for open links at once, a lower one for new links only.
- `watch` adds another socket to the same wait. It exists for the TCP sockets of an exit and of the SOCKS listener. A caller passes an `Arc<TcpStream>` or `Arc<TcpListener>` on every platform, because `Source` is implemented for whatever has a file descriptor on Unix or a socket on Windows. The socket must be non-blocking. Readiness is a level: the handler consumes it or changes the interest. The handler keeps its own clone of the `Arc` to read and write.
- `offload` runs work that computes for long, and `offload_blocking` runs work that waits for something outside the process; see Threads.

No call here panics on an unknown id, a length or an order of calls that the network can cause.

## Poll loop

```rust
pub fn bind(addr: SocketAddr) -> std::io::Result<UdpSocket>;

pub fn run<H: Handler>(
    node: Node<H>,
    socket: UdpSocket,
    wakeup: WakeReceiver,
    offload: Offload,
) -> Result<H, IoError>;

pub enum Offload {
    Inline,
    Worker,
}
```

`run` blocks the calling thread until the handler calls `Io::stop`, then returns the handler. A caller that needs its own thread starts one. The only blocking call in the loop is `rustix::event::poll`. It waits on the UDP socket, the wakeup descriptor and the watched descriptors, in that order.

One pass of the loop has these steps, in this order:

1. **Wait.** The timeout is `Node::next_deadline`, and none if there is no deadline. It is zero in one case only: step 6 of the last pass stopped at its 64 visits. After `WouldBlock` something is left to send as well, but the loop cannot send it yet, so the timeout stays `Node::next_deadline` and the wait also ends when the UDP socket becomes writable (test `full_socket_does_not_spin`). There is no fixed tick: a node with nothing to do sleeps until a datagram or a wakeup arrives (test `simnet_idle_node_has_no_deadline`). `EINTR` counts as a pass in which nothing is ready.
2. **Read the clocks**, once. Every handler call of the pass sees the same `Now`.
3. **Wakeup.** If the wakeup descriptor is readable, clear it, then call `on_done` for each finished job and `on_wakeup` once.
4. **Receive.** Read at most 4 batches of at most 8 buffers of 65,535 bytes. A buffer that the kernel coalesced (GRO) is split at its stride. Each datagram goes to the endpoint with its source address, its local address and its ECN mark. Then handle the watched descriptors that are ready.
5. **Timers.** Fire every deadline at or before `Now`, earliest first. Then deliver the events that steps 3 to 5 caused, until there are none.
6. **Send.** Visit the links that have something to send in turn, starting after the link that was served last. One visit sends one `poll_transmit` result of at most `min(max_gso_segments, 10)` segments. Stop when no link has anything to send, or after 64 visits.

The limits in steps 4 and 6 keep one busy link from holding up timers and other links. They can be tuned in P3-T3; the order of the steps cannot change without a change here.

**The socket.**

- One UDP socket per node, non-blocking, with quinn-udp's settings (no fragmentation, ECN and local address on receive, GSO and GRO where the kernel has them).
- `bind` turns `IPV6_V6ONLY` off for an IPv6 address, so `[::]` serves both families. When the system has no IPv6, a client binds `0.0.0.0`.
- The loop maps IPv4 destinations to IPv4-mapped IPv6 on such a socket, and maps source addresses back before `Node` sees them. No code above the loop ever sees an IPv4-mapped address, so the prefix rules of `path.md` and the rate limits of a relay always work on the real family.
- `bind` asks for 1 MiB of send and receive buffer and takes what the system gives.

**ECN.** The ECN codepoint of every transmit goes to the socket, and the mark of every received datagram goes into the endpoint. A socket that cannot do this still works; quinn-proto then stops using ECN on the path by itself.

**Send errors.**

- `WouldBlock`: step 6 ends. Keep that one transmit, wait for the socket to become writable as well, and call `poll_transmit` for no link until it is sent. The next step 6 after the socket has become writable sends it first. Until then steps 2 to 5 go on as usual.
- Message too large: drop it. Path-MTU probes rely on that.
- Any other error for one destination (unreachable, refused, no route): drop the datagram and go on. Loss recovery and the idle timeout decide about the link. An error is never logged with its address.
- A receive error that belongs to one peer (such as a refused port) is skipped. Any other receive error ends `run` with `Os`.

**Stopping.** `stop` closes every link with code 9 (SHUTDOWN), sends what the closing links still have to send for at most one pass, and returns. It does not wait for the drain period.

**What the loop does not do.** It sends no keep-alive, does no path migration and keeps no list of past links. A link that fails is reported once and forgotten. Reconnecting is a decision of the client or the relay above.

## Wakeup

A wakeup makes a sleeping thread look at a queue. It carries no data. The queue is an ordinary channel (`std::sync::mpsc`) that belongs to the caller.

```rust
pub fn wakeup() -> std::io::Result<(Waker, WakeReceiver)>;

impl Waker {
    pub fn wake(&self);
}

impl WakeReceiver {
    pub fn waker(&self) -> Waker;
    pub fn clear(&self);
    pub fn raw_handle(&self) -> i64;
}
```

`Waker` is `Clone + Send + Sync`. `WakeReceiver` is `Send + Sync`. `wake` never blocks and never fails: a full pipe or counter means that a wakeup is already pending.

**Order.** The sender puts its item in the queue first and calls `wake` second. The receiver calls `clear` first and drains the queue second. With this order no item is left in the queue without a pending wakeup. Any number of `wake` calls before a `clear` count as one.

There are two uses, in opposite directions:

| | Loop wakeup | Application wakeup |
|---|---|---|
| Written by | any thread that queues work for the loop: `caligo_send` and the other ABI calls, a finished or panicked `offload` or `offload_blocking` job | the `caligo-io` thread, after it queues an event |
| Waited on by | `run`, in `poll` | the game or engine, which may wait on the handle from `caligo_wakeup_handle` |
| Cleared by | `run`, before `on_done` and `on_wakeup` | `caligo_poll`, before it drains the event queue |
| State | internal | readable as long as an event is queued |

`caligo_poll` can return with events left, because the caller's array was full. It then calls `wake` again before it returns, so the handle stays readable. A game that polls every frame can ignore the handle.

The application must only wait on the handle. It must not read from it, write to it or close it. It stays valid until `caligo_ctx_free` is called: the library closes it inside that call, so no thread may still wait on it then.

**Platforms.**

| Platform | Loop wakeup | Application wakeup | `raw_handle` |
|---|---|---|---|
| Linux, Android | eventfd, non-blocking, close-on-exec | eventfd, the same | the file descriptor |
| macOS, iOS | pipe, both ends non-blocking and close-on-exec | pipe, the same | the read end |
| Windows | a loopback UDP socket in the same wait (verify) | an event object with manual reset | the `HANDLE` |

Day 1 builds the Linux and Android column. The macOS row is checked when that library is first built. The Windows loop is open: rustix raises the SDK above its crate limit there (PLAN.md section 6.2), so either the wait is written without rustix or the owner raises the limit. Nothing outside `run` and `wakeup` depends on the answer: the rest of the API, `Io::watch` included, has the same names and compiles on Windows.

## Timers

```rust
pub struct Now {
    pub mono: Instant,
    pub boot: BootTime,
    pub unix: UnixTime,
}

pub struct BootTime(pub Duration);
pub struct UnixTime(pub u64);

pub enum Deadline {
    Mono(Instant),
    Boot(BootTime),
}

impl Now {
    pub fn system() -> Now;
    pub fn after(&self, delay: Duration) -> Deadline;
    pub fn expiry(&self, at: UnixTime, longest: Duration) -> Option<BootTime>;
}
```

Three clocks, each with one job:

| Clock | Linux and Android source | Stops in suspend | Used for |
|---|---|---|---|
| `mono` | `std::time::Instant` (`CLOCK_MONOTONIC`) | yes | quinn-proto's timers, retry delays, circuit build timeouts, RTT |
| `boot` | `CLOCK_BOOTTIME` through `rustix::time` | no | the expiry of tickets, sessions and credentials |
| `unix` | `std::time::SystemTime` | no, and the user can set it | the validity of directory documents and certificates (`dir.md`, section Time) |

On Apple systems `CLOCK_MONOTONIC` already runs through sleep and is the source of `boot` (verify when the library is built); Windows is decided with its loop.

**Expiries survive suspend.** An expiry that arrives as Unix time is turned into a boot-time deadline once, when it is received:

```text
expiry(at, longest) = none                                 if at <= unix
                    = boot + min(at - unix, longest)       otherwise
```

`longest` is the longest lifetime that the document type allows (10 minutes for a ticket or a registration, `hub.md`). It bounds the damage of a client clock that is behind: such a client keeps a ticket for at most `longest`, and changing the clock afterwards changes nothing. Whoever signed the document applies its own clock.

**Two rules for every expiry:**

1. It is checked at the moment of use, by comparing `Now::boot` with the stored `BootTime`. A timer that fires on it is only a convenience, for example to raise an event.
2. `poll` measures its timeout on the monotonic clock. After a suspend a `Deadline::Boot` can therefore fire late, by at most the time that was left when the device went to sleep. Rule 1 makes that harmless, and there is no periodic wakeup to correct it (test `deadline_boottime`).

**Running timers.**

- `next_deadline` is the time until the earliest of: `Connection::poll_timeout` of every link, the 10-second link limit of `link.md`, the tail probe of every game link, and the handler's timers. It is zero if one has passed.
- The node keeps the deadlines in one ordered set, so a pass costs time proportional to the timers that fire and not to the number of links.
- The timeout of `poll` is rounded up to the resolution of the system call, never down, so the loop does not spin just before a deadline.
- A handler timer fires once. `cancel_timer` before it fires guarantees that `on_timer` never sees it. Timers with equal deadlines fire in the order they were set.
- quinn-proto gets `Now::mono` in every call and never sees another clock.

**Tail probe.** On a game link, `game.md` asks for an ack-eliciting PING a fixed time after a tick when nothing else is queued. The loop arms this timer after step 6 sent application data on the link, arms it again when more is sent, and calls `Connection::ping` when it fires. The PING itself does not arm it.

## Threads

| Process | Threads that run this crate | Offload |
|---|---|---|
| SDK context (`libcaligo`) | `caligo-io` runs `run`; `caligo-crypto` runs offloaded jobs | `Worker` |
| caligod | the same two | `Worker` |
| `caligo-relay` on day 1 | one; an exit also has up to 8 threads for name lookups | `Inline` |
| `caligo-dirauth` | one | `Inline` |
| Tests on `SimNet` | the test's thread | `Inline` |

An SDK context owns exactly these two threads. Neither it nor caligod calls `offload_blocking`. Worker threads for a relay's handshakes come in M1a.

**One owner.** The thread in `run` owns the endpoint, every link, every circuit and the handler. Nothing else touches them, so there is no lock around protocol state. Other threads reach the handler only through a queue and a wakeup.

**Offloading.** With `Offload::Worker`, `run` starts one thread named `caligo-crypto` and a queue of 64 jobs. `offload` returns `Busy` when the queue is full; the caller then refuses or retries that piece of work and never waits. Jobs run one at a time, in order. A result comes back as `on_done`. With `Offload::Inline` the job runs during the call, and `on_done` still comes only after the handler has returned, so a handler behaves the same in both modes. A job given to `offload` only computes. It never waits for a socket, a file or another thread, because with `Inline` the whole loop would wait with it.

These go through `offload`: circuit handshakes (`handshake.md`), every composite signature check of a directory document (`dir.md`), and ticket and registration checks that need more than one Ed25519 operation. The loop itself offloads the signature checks and the signature of LINK_AUTH. The key exchange and the certificate check of TLS run on the loop thread, because quinn-proto calls them inside its packet handler; they happen once per link and are not in the path of a game tick on an existing link.

**Work that waits.** `offload_blocking` is for calls that block, and on day 1 the only one is the system's resolver at an exit. Under `run` such a job never runs on the loop thread, whatever `Offload` says, and never on `caligo-crypto`, where it would hold up handshakes.

- `run` starts up to 8 threads named `caligo-wait`, each when a job finds no idle one. A process that never calls `offload_blocking` never has them.
- At most 64 jobs wait for a thread. Past that, or when the system refuses the first thread, the call returns `Busy` at once.
- Results come back as `on_done`, in the order in which the jobs finish.
- `run` does not wait for these threads when it stops. Their results are dropped.

The two numbers can be tuned.

**Name lookups at an exit.** An exit makes one `offload_blocking` job for each BEGIN with a name and each RESOLVE.

- At most 2 lookups of one circuit are with `offload_blocking` at a time. The others wait with their streams, and the exit serves the waiting circuits in turn, so a single circuit cannot take all the threads. After `Busy` the exit tries again at the next `on_done`.
- A lookup without a result 10 seconds after its message arrived is over: the exit answers END with TIMEOUT, or RESOLVED with FAILED, and drops a result that comes later. If no thread has taken the job by then, the job returns without a lookup.
- Someone with many circuits can still fill all 8 threads with names whose servers never answer. Other lookups at this exit then wait or time out. Datagrams, timers, cells, links and streams that are already open are not affected.

A job owns its inputs. Secrets in it are in zeroizing types, like everywhere else. A job whose link or circuit has gone still finishes, and the handler drops the result.

**Panics.** A panic in a job of either kind ends its thread, which writes the loop wakeup, and `run` returns `WorkerPanicked` at the next pass. A panic in the handler unwinds out of `run`. The SDK catches both at the top of its `caligo-io` thread, as `docs/sdk/c-abi.md` requires; the daemons abort.

**The application side.** `caligo_send` and the other ABI calls put a command in a bounded queue and call `wake`. Received messages and events go into the queue that `caligo_poll` drains. The limits of both queues are in `docs/sdk/c-abi.md` and `game.md`.

## Mock clock

```rust
impl MockClock {
    pub fn new(unix: UnixTime) -> Self;
    pub fn now(&self) -> Now;
    pub fn advance(&mut self, by: Duration);
    pub fn suspend(&mut self, by: Duration);
    pub fn set_unix(&mut self, unix: UnixTime);
}
```

- `advance` moves all three clocks. `suspend` moves `boot` and `unix` and leaves `mono` where it is, as a sleeping device does. `set_unix` moves only `unix`, forwards or backwards, as a user does.
- `mono` starts at the real `Instant` at which the clock was made, because an `Instant` cannot be made from a number. Only differences matter, and a test must not compare it with a real clock. `boot` starts at 1,000 seconds.
- Fractions of a second that `advance` and `suspend` add carry over in `unix`.
- The mock clock never moves by itself.

`Node` takes a `Now` in every call, so a test can drive a single node with a `MockClock` and no network at all.

## Mock network

```rust
impl SimNet {
    pub fn new(seed: u64, unix: UnixTime) -> Self;

    pub fn add<H: Handler>(&mut self, addr: SocketAddr, node: Node<H>) -> NodeId;
    pub fn remove(&mut self, node: NodeId);
    pub fn with<H: Handler, R>(
        &mut self,
        node: NodeId,
        f: impl FnOnce(&mut H, &mut Io<'_, H::Done>) -> R,
    ) -> Option<R>;
    pub fn waker(&self, node: NodeId) -> Waker;

    pub fn set_default_path(&mut self, path: PathSpec);
    pub fn set_path(&mut self, from: SocketAddr, to: SocketAddr, path: PathSpec);

    pub fn now(&self) -> Now;
    pub fn step(&mut self) -> bool;
    pub fn run_for(&mut self, time: Duration);
    pub fn run_until(&mut self, limit: Duration, done: impl FnMut(&mut SimNet) -> bool) -> bool;
    pub fn suspend(&mut self, node: NodeId, by: Duration);

    pub fn trace(&self) -> &[SimPacket];
}

pub struct PathSpec {
    pub delay: Duration,
    pub jitter: Duration,
    pub loss_ppm: u32,
    pub ce_ppm: u32,
    pub mtu: u16,
}

pub struct SimPacket {
    pub at: Duration,
    pub from: SocketAddr,
    pub to: SocketAddr,
    pub ecn: Option<EcnCodepoint>,
    pub data: Vec<u8>,
    pub fate: Fate,
}

pub enum Fate {
    Delivered,
    Lost,
    TooBig,
    NoRoute,
}
```

`SimNet` is part of the public API of `caligo-io`, without a cargo feature: other crates use it in their tests, and a program that never calls it does not contain it.

**Time.** All nodes share one `MockClock`. `step` moves it to the next event (a datagram that arrives, a node's deadline or a pending wakeup), handles that event and returns `false` when there is none. Events at the same time are handled in the order in which they were created. `run_for` moves the clock to the end of the period even when nothing happens. `run_until` calls `done` after each step and returns whether it became true before the limit. A handler takes no virtual time.

`suspend` holds one node: its datagrams are lost, its timers do not run, and when it returns its `boot` and `unix` have moved on while its `mono` has not. The other nodes go on. `SimNet` keeps this offset per node.

**The network.**

- A path has one direction. The default path has a delay of 5 ms, no jitter, no loss, no CE marks and an MTU of 1,500.
- A datagram arrives after `delay` plus a random time from 0 to `jitter`, but never before one that was sent earlier on the same path. Paths do not reorder.
- `loss_ppm` and `ce_ppm` are per datagram. A datagram without an ECT codepoint is lost instead of marked.
- A datagram whose IP packet (payload plus 28 bytes for IPv4 or 48 for IPv6) is larger than `mtu` is dropped. The sender gets no error.
- A transmit with segments is split into its datagrams before any of this.
- There is no model of bandwidth or queues. Tests of congestion belong to the netns testnet.

**Determinism.** The random numbers of the network come from a SplitMix64 generator with the given seed, and `add` derives each node's `seed` from it when the node has none. The same test with the same seed gives the same number, order, sizes, times and fates of datagrams. It does not give the same bytes, because keys come from the operating system. `Node` must not depend on the iteration order of a hash map, or this breaks (test `simnet_same_seed_same_trace`).

**What differs from `run`.**

- `watch` returns `Unsupported`. Code that needs a TCP socket takes a trait at its own boundary and gets a test double.
- `waker` returns a `Waker` that sets a flag inside `SimNet`; the node's `on_wakeup` comes at the current virtual time.
- `offload` and `offload_blocking` are always inline. A handler that looks up names takes the resolver as a trait, and a test gives it one that answers at once.

**Relation to `caligo-sim`.** `caligo-sim` starts the real programs in network namespaces, with real sockets and clocks. It does not use this crate. A property that holds only on `SimNet` is a unit-test result; the acceptance checks run on the testnet.

## Tests

P2-T3 builds the loop and at least these tests. The names are prefixes.

| Test | What it shows |
|---|---|
| `simnet_two_nodes_link_up` | `Up` on both sides, with the right `peer` |
| `simnet_same_seed_same_trace` | determinism |
| `simnet_idle_node_has_no_deadline` | a node without links and timers has no deadline |
| `simnet_loss_recovers` | a stream arrives whole at 5% loss |
| `simnet_ce_mark_reaches_endpoint` | ECN goes through in both directions |
| `full_socket_does_not_spin` | under `run`, with a socket whose send buffer is full for 1 second and no deadline before that: at most a handful of passes in that second, a wakeup and a received datagram are still handled, and the kept transmit goes out first when the socket is writable |
| `relay_limits_follow_consensus` | `set_relay_limits` with a higher stream limit lets the peer of an open relay link open more streams; a lower one changes only links that come up later |
| `link_closed_clock` | a responder whose certificate has ended by the initiator's clock gives `Clock`, one with another identity gives `Identity`, and neither raises `Up` |
| `link_refused_is_told` | a responder whose `on_incoming` returns `Refuse` gives the initiator `Refused` after one round trip and no `Up`; one that returns `Ignore` gives another reason, and only when the time limit of `link.md` is over |
| `wakeup_no_lost_item` | many threads, the order of section Wakeup, no item left behind |
| `wakeup_coalesces` | many `wake` calls, one `on_wakeup` |
| `wakeup_readable_while_queued` | the application handle, with a full array |
| `offload_blocking_keeps_loop_running` | under `run` with `Offload::Inline`, 8 jobs that block until the test releases them; meanwhile another link comes up, its stream is served and a timer fires on time; the 65th waiting job gets `Busy`; the results arrive after the release |
| `deadline_boottime` | a ticket expires over `MockClock::suspend` and is refused at its next use |
| `game_link_ack_frequency` | a game link asks for the ACK settings of `game.md`, another link asks for none |
