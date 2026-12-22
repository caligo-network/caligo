# Path selection

This file says which relays a client uses, in which order it picks them, which picks are forbidden and when it gives up. The crate `caligo-client` implements it; the pool function of section Pool size is in `caligo-netdoc`, because the signing tool, clients and the meeting-relay draw share it.

Other files own what surrounds it:

| Subject | File |
|---|---|
| Relay entries, flags, capabilities, the network root, the complete list of test-network exceptions | `dir.md` |
| The meeting-relay draw: who is in M's pool, the seed and the draw itself; the CLASH answer | `hub.md` |
| Links, circuits and their handshakes | `link.md`, `handshake.md`, `wire.md` |
| Status flags and return codes of the SDK | `docs/sdk/c-abi.md` |

Parts marked **M1a** or later are specified now and not built on day 1. Everything else is day 1.

## Lanes

| Circuit | Hops, in order | Last hop is |
|---|---|---|
| Directory | guard | the guard |
| Web (W) | guard, middle, exit | drawn |
| Admission and other service hubs | guard, middle, hub | fixed by the studio record |
| Game over G2 | game guard E, meeting relay M | fixed by the draw of `hub.md` |
| Game over G1 | meeting relay M | fixed by the draw of `hub.md` |

- A service attaches to its hub over a direct link and a 1-hop circuit. It is not hidden.
- The *guard* here is the client's own web guard (section Guards). The SDK has one too, for directory and admission circuits. E is a different relay (section Game guard E).
- Only G1 shows the client's address to M. It is a choice of the player and never the result of a failure: when E cannot be reached the session fails, and no code path connects to M directly instead.
- **Order of selection.** The last hop first, if it is drawn. Then the guard: the first usable one that passes the constraints against the last hop. Then the middle.
- **Relays that can be used** for anything have the flags Running and Valid. A Guard has `G`. A middle has `F`. An exit has `X`, a policy that accepts the port, and no `B`. All flags count only with their capability (`dir.md`, section Microdescriptor).
- **Vanguards (M1a).** Circuits whose last hop someone else chose get their middle from 4 relays kept 1 to 12 days each (Tor proposal 333). On day 1 that middle is a random Fast relay, so a hub that sees many circuits of one client can learn its guard sooner.
- **Age.** A web circuit takes new streams for 10 minutes after its first one, and closes when its last stream ends after that. A game circuit lasts as long as its session. A directory circuit closes after its fetch.

**A weighted draw** for a client's own choice takes a uniform random integer r with 0 ≤ r < total from the operating system's generator, by rejection and not by a remainder. It walks the pool in ascending fingerprint order and takes the first relay at which the running sum of capped weights exceeds r. The draw of M replaces r by the value that `hub.md` defines.

## Guards

A client enters the network through few relays and keeps them for long, so that a hostile relay has few chances to see its address.

**The sample.** The client draws 20 relays from the pool of all Guard relays, by capped weight and without replacement. The minimums and the caps are applied once, to the whole pool, and not again between the draws (section Pool size, several draws from one pool). If the pool has fewer than 20, the client takes all. Each member gets its own lifetime, uniformly random from 90 to 150 days. The order of the draw is the order of preference, and it never changes.

**In use** are the first 3 members that are usable and belong to 3 different families: 1 *primary* and 2 *backups*. If there are not 3 families, there are fewer backups. A member is usable when it is in the current consensus as Running, Valid and Guard, and is not expired. A guard in use that shares a family with the E in use is left out for as long as that lasts (section Game guard E). It keeps its place among the 3, so no other member moves up because of E: otherwise a refusal by E, which moves a session to the backup E, could show the user's address to one more web guard. While the client has only an expired consensus, that one stands in for the current one, for directory circuits and nothing else (`dir.md`, section BEGIN_DIR).

**An attempt** at a guard is a link to it, unless one is open, and one CREATE on it. It has one of five results:

| Result | What the client saw |
|---|---|
| served | a CREATED that passes the checks of `handshake.md` |
| refused | LINK_AUTH verified. Then, before CREATED, the circuit closed with REFUSED, RESOURCE_LIMIT or SHUTDOWN, or the link with RESOURCE_LIMIT or SHUTDOWN |
| broken | LINK_AUTH verified. Then, before CREATED, the circuit or the link closed with any other code but TIMEOUT, HANDSHAKE_FAILED included, or a CREATED came that does not pass the checks |
| undecided | Before LINK_AUTH had verified, the QUIC connection was refused (`Refused` in `io.md`) or closed with RESOURCE_LIMIT or SHUTDOWN. Or everything in LINK_AUTH held except the time (`Clock` in `io.md`) |
| silent | anything else: no route, no link within the limit of `link.md`, another error of QUIC or TLS, a LINK_AUTH that proves another identity or fails another check, or no answer to CREATE within 10 s |

- The first three are *answers*: only the guard itself can give them. A silent attempt can be the work of the device, of its network or of the guard.
- *Undecided* is neither an answer nor a failure, and no rule counts it as either. A refused connection is what a guard at its connection limit sends, but anyone on the path can forge it, so it does not prove that the network works. A certificate outside its time means, as a rule, that the device's clock is wrong.
- A relay that is over a limit says so: it refuses the connection (`io.md`, section Handler) or closes the circuit with RESOURCE_LIMIT. It never leaves either without an answer, because a client would take it for dead.
- If a CREATE on a link that was already open is silent, the client closes that link and tries once more over a new one. Only that attempt has a result. A link that ends for whatever reason is no result; the client opens a new one when it needs it.
- A guard that serves no newer directory documents has no other result than served: circuits go on through it, and `dir.md`, section BEGIN_DIR, says whom the client asks for the documents next.

**Dead ends.** A guard can answer every CREATE and then close or swallow every EXTEND. A circuit has come to a *dead end* when, after CREATED and before a valid EXTENDED from its second relay, the guard closes it, the link ends or an EXTENDED fails the checks, or when no EXTENDED has come 10 seconds after the EXTEND. The build timeout does not change this, however short it is: the client lets a circuit that has reached it go on (section Build timeout, late circuits), and that circuit too is a dead end when its 10 seconds are over without a valid EXTENDED. Only a circuit that the client itself closes earlier is none.

- One dead end says nothing about the guard, because the second relay can be the cause, and the close code can come from it. The client builds the next circuit at once, unless it has done so already at the build timeout. A circuit that still waits for its EXTENDED stays open beside it and can be used until its own build timeout: the first one that is complete is taken.
- After 3 dead ends in a row at one guard, the guard is *stuck* if the second relays of these circuits belong to at least 2 different families. If they are all of one family, the count goes on until a dead end with another family comes. So one family of middles alone cannot move a client away from a guard, however many relays it has. The count is kept in memory. A valid EXTENDED from a second relay, or a round without an answer, sets it to 0, and the guard is no longer stuck.
- An attempt at a stuck guard goes one step further: it is *served* only when a circuit gets its first EXTENDED, and a dead end makes it *refused*. The guards behind it therefore carry the circuits, it is tried again after the waits of a refusal, and dead ends alone bring in no further member.
- A directory circuit has no second relay. For it the CREATED of a stuck guard is enough, but this does not count as served in rules 1 and 5.

**Rounds.** Whenever something needs a circuit, the client asks the guards in use in order and takes the first that serves. One pass through them is a *round*. Requests that wait at the same time share it.

1. **A guard does not serve.** The client asks the next one at once. It asks the earlier guard again after a wait: after *refused* or *undecided* a random 10 to 60 seconds, doubling each time in a row up to 5 minutes; otherwise 1 minute, doubling up to 30 minutes. When the earlier guard serves again, new circuits go through it. Existing circuits stay.
2. **No guard serves.** The requests go on waiting or fail by their own limits. The next round asks all guards in use again, whatever is left of their waits.
3. **A round without an answer.** If no guard in use has answered in a round, and no other relay has answered this process from 1 minute before the round to its end, the client takes its own network to be down. The round counts for nothing: nobody has failed and all waits end. The next round begins 1 minute later, with the primary, and this wait does not grow.
4. **A round with an answer.** Otherwise the network works. The guards that were broken or silent in this round have *failed*; one that refused or was undecided has not. The next round comes after a random 10 to 60 seconds, doubling up to 5 minutes.
5. **Further members.** The *failing time* says for how long the guards have failed without a break.
   - A round counts for it if somebody answered, no guard served and at least one guard in use failed. The time starts at the end of the first round that counts, and not when a guard last served.
   - It is over when a guard serves, after a round that does not count, and when more than 10 minutes pass without a round, time in suspend included. The next round that counts then starts a new one. A client that needed no circuit for an hour therefore begins at 0.
   - At the end of a round in which the failing time has reached 10 minutes, with at least 3 rounds in it, the client also asks the next usable member of the sample, in order. A member that shares a family with the E in use is passed over. From then on the added member is asked in every round, after the guards in use.
   - The failing time then starts again, with the round in which the member was added, and a round counts only if the member added last has failed in it too. So one more can follow after 10 more minutes. If the last one only refuses or is undecided, none follows.
   - As soon as a guard in use serves, the client uses no further member. If it needs one later, it begins with the same ones, because the order never changes.
6. The client never uses a relay outside the sample as a guard, and never skips the guard.

**What this protects.** Each relay that is contacted learns the user's address.

- **An outage of the device's own network adds no relay.** In rounds without an answer the client contacts the guards in use and nobody else, however long that lasts. When the network comes back, the first relay to hear from it is therefore one of these. The client asks for proof because nothing else is reliable: a route, an address from DHCP, a DNS answer, an ICMP message and a TLS handshake without a valid LINK_AUTH can all come from a captive portal or an attacker beside the user.
- **Refusals add no relay.** A guard that only refuses has not failed, whether it refuses circuits, connections or every EXTEND, and a further member comes in for a failed guard only. While a guard refuses, for example because many users share an address and reach its limits, the backups carry the circuits.
- **A wrong clock adds no relay.** Guards whose certificates are outside their time by the device's clock are undecided.
- **The price.** Three guards that are all gone look the same as a dead network. The client then stays without circuits and says that no guard answers. While it runs this hardly happens, because a relay that is down leaves the consensus, is no longer usable, and the next member takes its place. It can happen to a client that was switched off for weeks. The way out belongs to the user: an explicit reset that throws the sample away and states that new relays will see the address. On day 1 this means stopping the program and deleting the file with the guard state. Neither the client nor a site, a game or a relay can cause it.

**What the client does in each case.** E and its backup follow the same rules, with the differences of section Game guard E.

| Case | Web guards | E and its backup | What brings the client back |
|---|---|---|---|
| No network at all | silent, no answer: the 3 in use, once a minute | the join fails with UNAVAILABLE; nothing counts | the next round, primary first |
| Captive portal, or a firewall that drops UDP | the same; what the portal answers is no LINK_AUTH | the same | the same |
| One does not answer | the next one in use, at once; tried again after 1 to 30 minutes | the backup E, at once; E moves behind it if the backup serves | the earlier guard serves again |
| One refuses the circuit or the connection | the next one in use, at once; tried again after 10 seconds to 5 minutes | the backup E for this session; E keeps its place | the same |
| One answers CREATE, but its circuits come to dead ends | after 3 in a row, with second relays of 2 families, the next one in use; tried again after 10 seconds to 5 minutes | the backup E for this session, at once; after 3 such joins in a row E moves behind it | a circuit through it gets its first EXTENDED |
| One accepts and then fails the handshake | as for one that does not answer | as for one that does not answer | the same; after HANDSHAKE_FAILED also newer documents |
| All are silent | as without a network, unless another relay such as E answers: then as when all fail the handshake | as without a network, unless the web guard answers: then both have failed | the next round; for E also a new pair after 24 hours of failure |
| All refuse, circuits or connections | the 3 in use, after 10 seconds to 5 minutes, or once a minute if nobody gives an answer; no further member | the join fails with UNAVAILABLE; no new pair | one of them serves |
| All come to dead ends | the 3 in use, after 10 seconds to 5 minutes; no further member | the join fails with CLOSED, because M cannot be reached; no new pair | a circuit gets its first EXTENDED |
| The device's clock is wrong, so that no certificate is valid | the 3 in use, once a minute; no further member. The client reports the clock (`link.md`, section Checks) | the join fails with UNAVAILABLE; nothing counts | the clock is right |
| All fail the handshake | after 10 minutes one further member, then at most one every 10 minutes. With an expired pair of documents also the fallback list (`dir.md`, section BEGIN_DIR) | the join fails with UNAVAILABLE; a new pair after 24 hours | one of them serves |
| Some refuse or come to dead ends, the others fail | as when all fail the handshake | the same; if one served and came to a dead end, no new pair | the same |
| The network comes back | the primary is asked first, at most 1 minute after the last round | E is asked first at the next join or round | |
| One leaves the consensus or loses its flags | not usable: the next member of the sample takes its place | counts as failed without being asked | a consensus that lists it again |

**Renewal.** A member leaves the sample when it expires, or when it has been out of the consensus or without the Guard flag for 20 days. When a new consensus is usable and the sample has fewer than 20 members, it is filled up by further draws, at the end of the order. The weights for them are again those of the pool of all Guard relays, the members of the sample included; only then are the members taken out. So 25 guards are enough to replace a member, although only 6 of them can still be drawn. An expired consensus changes nothing in the sample.

**Path bias (M1a).** The client counts circuit successes per guard. Below 70% over 150 circuits it warns the user, below 50% it drops the guard. Refusals under a guard's rate limits are counted apart.

**State.** The guard state is a file of its own in the state directory. It holds, for each member: fingerprint, position, day added, day of expiry and day last seen. It holds no results of attempts, no failure times, no circuit counts and no destination. A state file that does not parse is moved aside, reported and replaced by a new sample. A client that starts without a state directory (tests only) keeps the sample in memory.

## Game guard E

Every peer of a game session, the host included, reaches M through its own game guard E. M and the other peers see E's address and not the peer's.

- **Pool.** Relays with the Guard or the Meet flag in the client's region class. The draw is by capped weight.
- **Backup.** The client draws E, then one backup E from a different family, both from one pool with one set of weights (section Pool size, several draws from one pool). A pool of 10 relays in 10 families therefore gives both. Day 1 has these two; section E set extends them to four.
- **Lifetime.** Uniformly random from 30 to 60 days, drawn once for E and its backup together.
- **Shared.** On a desktop all games of a user share E and its backup through the SDK store, so many games do not mean many entry relays. On the Quest every app has its own. A process changes the shared state only under an exclusive file lock, and replaces the file in one step.
- **Never the web guard.** At any time, the guard in use and the E in use of one state directory are different relays of different families. The rule is applied in both directions when a relay is about to be used: E and its backup are drawn from relays that do not share a family with the primary guard, and a guard that shares a family with the E in use is left out, as section Guards says. A backup E that shares a family with the guard that now carries the circuits is left out too. A relay that is left out is not asked, and has neither answered nor failed.

**When E is not used for a session.** The client uses the backup E for that session when E

1. does not serve: its attempt is refused, broken, undecided or silent (section Guards), or it cannot be used under the current consensus or beside the web guard, or
2. conflicts with M: same relay, same family, same /16 or same /32 (section Constraints), or
3. shares a family with the game's admission operator (M1a), or
4. was refused by M with CLASH, because it conflicts with the host's E (`hub.md`), or
5. serves, but the circuit to M comes to a dead end: after CREATED it closes, or reaches its limit of 10 seconds (section Build timeout), before a valid EXTENDED from M.

A client asks each of the two at most once per join. If both are out, the join fails:

| Reasons | Code |
|---|---|
| 2, 3 or 4 for both | CLASH |
| 5 for both: M cannot be reached | CLOSED |
| every other mixture, also when both refuse and when the device has no network | UNAVAILABLE: a later join can succeed |

**Attempts at E** have the results of section Guards, and the code is the same. The pair takes the place of the guards in use, and there is no further member. Five things differ:

- A round for a join asks E, then the backup, each once, without regard to a wait that is left over from an earlier join.
- After a join in which neither served, the SDK goes on with rounds by the rules 2 to 4 of section Guards until one serves or the context ends.
- If neither has given an answer in a round, the SDK also asks its web guard for a 1-hop circuit, which it closes again. The web guard knows the address already, and its answer is the proof that the network works. In that case those of the two that were silent have failed, and those that were undecided have not.
- A member that cannot be used under the current consensus, because it has left it or lost a flag, is not asked and counts as failed in every round.
- E and its backup are never *stuck*. Reason 5 deals with a dead end in the same join. If E came to a dead end in 3 joins in a row, with Ms of at least 2 different families among them, and the backup reached the same M each time, E moves behind the backup. If the Ms are all of one family, the count goes on. It is kept in memory. A join in which E reaches M sets it to 0, and a join in which both come to dead ends does not count. Neither one join nor one family of Ms moves anything, because M alone can close the circuit, and it must not choose which of its two relays a client prefers. Dead ends never lead to a new pair, because then a relay could force one: if one of the two is dead and the other brings every circuit to a dead end, joins fail until the user resets the pair.

**The narrowing under the test network root.** In a pool below the production minimums, E and its backup are drawn from the relays *without* the Meet flag, as long as those have at least 2 families after the web-guard rule. The reason is the size of the day-1 testnet, with 3 guards and 2 Meet relays. A client whose E is a guard and whose backup is a Meet relay fails when the host uses that guard and the draw picks that Meet relay. With equal weights that is up to one join in six. With the narrowing a client's two relays are the two guards that are not its web guard; M is neither, and the host's E is at most one of them, so every join finds a way. This only removes candidates. It relaxes nothing.

## E set

**M1a.** The E set replaces E and one backup by four relays, so that an attacker who blocks one relay after another does not walk the client into his own.

- **Sample.** The SDK draws 4 relays from one pool with one set of weights, as above: E, the backup E and 2 reserves, each from a different family. Under the test network root a family may occur twice when there are too few, and the status says so (CONCENTRATED).
- **Order.** It uses the first member that serves, in the fixed order. A member that has failed while another one serves is *demoted*: it moves to the end of the order. It is not replaced. A member that refuses or is undecided keeps its place, and so does every member while the network is down.
- **What counts as a failure** is what counts for a guard, with the additions of section Game guard E. It is counted per member.
- **Closed set.** The SDK never draws outside the set before the set ends.
- **Unreachable.** The first round in which no member serves starts a time of 10 minutes, and the next member that serves ends it. When the 10 minutes are over, whatever the cause, the status shows E_UNREACHABLE until a member serves. Time without a round before that, such as a long game on a circuit that stands, does not count. If no member can be used under the current consensus, the status shows this at once.
- **End of the set.** A set ends when its lifetime is over, by 24 hours of failure, or when the user resets it. After any of the three the SDK draws a new set. It does so because of failure at most once in 30 days. Every new set is subject to the exposure budget.
- **24 hours of failure** are a failing time as in rule 5 of section Guards, with the members of the set in place of the guards in use. They start at the end of the first round in which somebody answered, no member served and at least one failed. They are over when a member serves, after a round without an answer or without a failure, and when more than 10 minutes pass without a round. So neither an outage of the device's own network nor a day without a game ends a set. If all members only refuse or are undecided, none has failed, and the set stays. The time is kept in memory. One case needs no rounds, because the documents show it: no member can be used under the current consensus, and the state gives for each a day last usable that lies at least 2 days back.
- **No early end** comes from the game, the studio or a peer. No SDK function resets E. On day 1 the user does it by deleting the file with the E state while no game runs.
- **State.** The E state is a file of its own. It holds, for each member: fingerprint, position and day last usable; for the set: the day of its end and the day of the last new set because of failure. It holds no results of attempts.

**Day 1** applies the same rules to the two relays it has: fixed order, demotion, no draw outside the pair, E_UNREACHABLE after 10 minutes, and a new pair after 24 hours of failure, at most once in 30 days.

The architecture gives E a lifetime of 30 to 60 days and also says that the set is sampled in each 30-day period. Here the lifetime decides, and the 30 days bound how often a set can be replaced early.

`caligo-client` has one implementation for web guards and the E set, with these settings:

| Setting | Web guards | E set | Day-1 E |
|---|---|---|---|
| Members | 20 | 4 | 2 |
| In use at a time | 3 | all | all |
| Lifetime | 90 to 150 days, each member | 30 to 60 days, the set | 30 to 60 days, the pair |
| Families | the 3 in use differ | all differ | both differ |
| Outside the set | never | never | never |
| 3 dead ends in a row | stuck | moves behind the next member | moves behind the backup |
| Pool | Guard relays | Guard or Meet relays of the class | the same |

## Exposure budget

**M1a**, together with the E set. At most **6 different relays** may see a device's address as its E in any window of 30 days.

- **What counts.** A relay counts from the first datagram that is sent to it as E, whether or not it answers. It counts once in a window, however often it is used. Members of a set that were never contacted do not count.
- **Why a contact happened does not matter**: a failure, a new set, travel to another class or metro, a profile switch and a retry after CLASH all count.
- **Travel.** For another metro (M2) or class the SDK may contact at most 2 relays there. It keeps the E of the old place for the return.
- **When the budget is spent**, the SDK contacts only relays that already count. If none of them works, it reports E_UNREACHABLE. It keeps an expired set in use rather than exceed the budget, and replaces it when enough contacts have left the window.
- **Reset.** Only the user can open a new budget, with an explicit action that names the cost. The status shows that it happened. A game cannot do it.
- **State.** For each counted relay: its fingerprint and the day of the first and the last contact, kept until 30 days after the last one. Desktop games share it with E.
- **Clock.** Days come from the system clock. When the clock goes backwards, no entry is dropped, so a clock change can only make the budget smaller.

Day 1 has no budget. With 2 relays per pair and at most one early replacement in 30 days, a day-1 client contacts at most 4 relays as E in 30 days, or 6 when a regular renewal falls into the same window.

## Region class

A region class is a coarse place, so that game traffic does not cross the world. It costs up to log2(12), about 3.6 bits, of location towards the studio, the other peers, E and M.

| Number | Class | Nearest class |
|---|---|---|
| 0 | unknown; never valid for a relay or a pool | |
| 1 | Oceania | 3 |
| 2 | East Asia | 3 |
| 3 | Southeast Asia | 2 |
| 4 | South Asia | 3 |
| 5 | Middle East | 8 |
| 6 | Africa | 7 |
| 7 | Europe-West | 8 |
| 8 | Europe-East | 7 |
| 9 | North America West | 10 |
| 10 | North America Central | 11 |
| 11 | North America East | 10 |
| 12 | Latin America | 11 |

These numbers are the ones in consensus entries, in the messages of `hub.md` and in the SDK. "Nearest class" is the fixed table for the fallback in section Pool size.

**A relay's class** stands in its consensus entry, marked verified or unverified.

- From M1a the authorities take it from GeoIP and check it against the measurers' lowest RTT. Light in fibre needs 1 ms of round trip for 100 km. A claimed class is rejected when, for any measurer, RTT × 100 km × 1.2 is less than the distance in km from the measurer to the nearest point of the class. The factor is the margin of 20%. A class without a measurer within 30 ms is unverified.
- An unverified class means no Meet flag on the public network.
- On day 1 the class is the one in the topology file and is always unverified. A client under the test root uses it as it is.

**The client's class.**

- On day 1 it is a setting: in the SDK, REGION_CLASS of `docs/sdk/c-abi.md`, section Configuration, a u8 from 1 to 12. The testnet's configuration gives each client the class that the topology file states. A game client without one cannot start a session.
- From M1a it is the user's setting, or else the class of the operating system's time zone. The client compares it with its lowest RTT to its own guard, if the guard's class is verified. If the RTT is too short for the claimed class by the rule above, it uses the guard's class and reports that.

**A client never ranks relays by an RTT that it measured itself.** Such a choice would tell where it is, and others could influence it. The two exceptions are the build timeout and, from M1b, the choice between two legs that are already built.

**Later.** Super-classes for slow genres come in M1a, metros and zones in M2. They add levels before the class in the fallback order of section Pool size.

## Constraints

Path selection takes a role and a list of typed constraints, and returns a relay or a typed reason. No caller filters relays itself.

```rust
pub enum Role {
    Guard,
    Middle,
    Exit { port: u16 },
    GameGuard { class: RegionClass },
}

pub enum Constraint {
    NotRelay(RelayId),
    NotFamilyOf(RelayId),
    NotSubnetOf(RelayId),
    NotAsOf(RelayId),
    WithoutMeetFlag,
    Profile(TrustProfile),
}

pub enum Rejection {
    NoDirectory,
    NoEligibleRelay { emptied_by: Step },
    PoolTooSmall { relays: u32, ases: u32, families: u32, cause: TooSmall },
    FamilyClash,
    SubnetClash,
    ProfileUnavailable,
    GuardsUnreachable,
    GameGuardUnreachable,
}

pub enum Step {
    Role,
    Class,
    Relay,
    Family,
    Subnet,
    As,
    Profile,
}

pub enum TooSmall {
    Minimums,
    Caps,
}

pub fn select(
    directory: &Directory,
    role: Role,
    constraints: &[Constraint],
) -> Result<RelayId, Rejection>;

pub fn select_many(
    directory: &Directory,
    role: Role,
    constraints: &[Constraint],
    held: &[RelayId],
    spread: Spread,
    count: usize,
) -> Result<Vec<RelayId>, Rejection>;

pub enum Spread {
    Relays,
    Families,
}
```

`select` draws one relay. `select_many` draws up to `count` relays from one pool, in the order of the draw, as section Pool size says. `held` are relays that the caller already has: they stay in the pool while the weights are computed, and are not drawn. With `Spread::Families` the drawn and held relays all belong to different families. Fewer relays than `count`, or none, is no error; a pool that is refused is.

`RelayId` is the redacting type of `wire.md`. A `Rejection` carries counts and kinds and never a relay or an address, so it can be logged.

**The rules for one path.** For any two relays of a circuit, and for E and M of a game session:

1. They are different relays.
2. They are not in one family.
3. Their IPv4 addresses are not in one /16.
4. If both have an IPv6 address, those are not in one /32.
5. Guard and exit of a web circuit have different AS numbers.

**Family.** Two relays with a family id in common are in one family, and so are two relays that are linked by a chain of such pairs. A relay without a family id is a family of its own. The *family label* is the lowest fingerprint of the family's relays in the consensus. It is computed once for each consensus, over all its relays, before any filter.

**Rejections.**

- `NoEligibleRelay` names the step after which no relay was left. The steps run in the order of `Step`.
- `FamilyClash` and `SubnetClash` concern relays that are fixed beforehand (a guard, a hub, E, M) and conflict with each other. The caller moves to its next guard or to the backup E, as the sections above say.
- `ProfileUnavailable` means that the profile's pool is too small or not known in this version.

**A retry keeps every constraint.** After a failure the caller asks again with the same list, or with more. No function removes a constraint, widens a pool or falls back to another profile. The only fallbacks that exist are the ones written in this file, and each shows in the status.

**Trust profiles.** `profiles-v1` has three: `standard`, `high-trust-entry` and `high-trust-ends`. These are the names in the `profiles` line of the consensus. Day 1 knows only `standard`, which is the default and adds no constraint; another one gives `ProfileUnavailable`. The other two come in M1a, with their relays from M3. M is always drawn under `standard`.

## Pool size

A pool is what is left of a role's relays after every filter. The weights of a pool are capped *after* filtering, because the filters change the shares.

**Minimums.** A pool needs at least **10 relays, 5 ASes and 4 families**. Otherwise it is refused with `PoolTooSmall`, which the SDK reports as POOL_TOO_SMALL. It is never silently widened.

**Caps.** Of the capped weight of a pool, at most

| Group | Share |
|---|---|
| one relay | 10% |
| one AS | 20% |
| one family | 25% |
| all relays of source class partner, and all of source class cloud-sold | 50% each |

There is no cap for the self-hosted class as a whole.

**The function.** Every peer of a game must compute the same weights, so the arithmetic is exact. All values are integers and every division rounds down. Sums and products need 128 bits.

```rust
pub fn capped_weights(
    pool: &[PoolRelay],
    network: Network,
) -> Result<Vec<u64>, PoolRefusal>;

pub struct PoolRelay {
    pub fingerprint: RelayId,
    pub weight: u32,
    pub as_number: u32,
    pub family: RelayId,
    pub source: SourceClass,
}

pub enum PoolRefusal {
    Empty,
    Minimums { relays: u32, ases: u32, families: u32 },
    Caps,
}
```

The input is in ascending fingerprint order and the result has the same order. `family` is the family label.

1. Relays of weight 0 keep weight 0 and are not counted. If no other relay is left, refuse with `Empty`.
2. Count relays, different AS numbers and different families. If one of the counts is below its minimum: on `Network::Public` refuse with `Minimums`; on `Network::Test` return the weights unchanged, times 65,536.
3. Set v[i] = weight[i] × 65,536.
4. **Check.** Let T be the sum of all v. If T is 0, refuse with `Caps`. For each group of the table, let S be the sum of its v and p its share in thousandths (100, 200, 250, 500). If S × 1,000 ≤ T × (p + 1) for every group, return v.
5. **Lower.** For the kinds of group in the order relay, AS, family, source class: compute T and every S of that kind from the current v. Then for each i whose group has S × 1,000 > T × p, replace v[i] by v[i] × T × p ÷ (S × 1,000).
6. Go back to step 4. After 1,000 rounds of step 5, refuse with `Caps`.

The check allows one thousandth more than the share. Without this tolerance, pools that just reach the limits would shrink for ever through rounding. A cap of 25% therefore means at most 25.1%.

**The minimums are not always enough.** Ten relays in four families cannot meet the caps: no relay may exceed 10%, so all ten need exactly 10%, and then some family has three of them, which is 30%. Such a pool passes step 2 and ends in `Caps`. The caller treats both the same way.

**Several draws from one pool.** The guard sample, E with its backup, and the E set take more than one relay. For them:

1. The filters, the minimums and `capped_weights` run once, over the whole pool. Relays that the client already holds are part of it.
2. Every held relay gets weight 0, with `Spread::Families` its whole family.
3. Each draw is a weighted draw (section Lanes) over the weights that are left. Then the drawn relay gets weight 0, with `Spread::Families` its whole family. No other weight changes.
4. The draws end when `count` relays are drawn or all weights are 0.

The minimums say how diverse the pool is that a client chooses from. A relay that has just been drawn does not make that pool less diverse, so it is neither filtered out nor counted again. For the same reason a pool under the test network root does not lose its caps in the middle of a sample. In a later draw a relay can have more than 10% of the weight that is left; the caps are a rule for the pool as a whole.

**Test vector.** 12 relays, each with its own AS, in 6 families of 2 neighbours, all self-hosted:

```text
weights  100 100 50 50 40 40 30 30 30 30 20 20
result   2641572 2641572 2641572 2641572 2621440 2621440
         1966080 1966080 1966080 1966080 1310720 1310720
```

It takes 5 rounds. P3-T1 adds this one, a pool for each refusal and one in which each kind of cap applies to `vectors/netdoc/`.

**Under the test network root**, a pool below the minimums keeps its weights uncapped, as step 2 says. A pool that reaches the minimums is capped as on the public network. The family rule, the subnet rules, the AS rule for guard and exit, and CLASH apply in both cases. A public-network client has no way to get this behaviour, because `network` comes from its network root (tests `caps_after_filtering`, `pool_too_small_refused`).

**Fallback of thin pools.** It applies to E and to M, and only to them:

1. Take the pool of the requested class. For M that is the class in the registration.
2. If it is refused, take the pool of the nearest class in the table of section Region class, with the same filters.
3. If that is refused as well, the session is refused with POOL_TOO_SMALL.

There is no third step: the nearest class of the nearest class is not tried. `hub.md` puts the requested class and the class used into the selection snapshot, and every peer repeats these steps and refuses a different result. Under the test network root a pool below the minimums is not refused, so step 2 happens there only when the class has no relay, or when its pool reaches the minimums and ends in `Caps`. The signing tool refuses a topology with a pool of the second kind (`dir.md`, section Test network root). The metro and the zone (M2) come before step 1.

Guards, middles and exits have no fallback.

## Build timeout

Slow circuits are given up, so that a user does not wait for the slowest relays.

- **Which circuits.** 3-hop circuits train the timeout and are subject to it. A 1-hop or 2-hop circuit has a fixed limit of 10 seconds, and a circuit to M is never dropped for being slower than others: M is fixed, so another try could not improve it.
- **What is measured.** The time on the monotonic clock from sending CREATE to the last EXTENDED. The link to the guard is up before the clock starts.
- **Record.** The last 1,000 build times, in memory only. They are not written to disk, because they say when and how much a client was active.
- **The value.** With fewer than 100 times in the record the timeout is 60 seconds. With 100 or more it is the 80th percentile of the record by nearest rank: of n sorted times, number ⌈0.8 × n⌉, counted from 1. It is recomputed after every 10 new times and is never below 100 ms or above 60 seconds.
- **Late circuits are still measured.** When a circuit reaches the timeout, the client starts another one and does not use the late one. It lets the late one finish, records its true time and closes it. After 60 seconds it closes it unfinished and records 60 seconds. If late circuits were left out, every update would cut another 20% and the timeout would shrink without end.
- **At most 20%.** In the long run the rule drops at most one build in five. An attacker who slows down honest relays gains no more than that.
- **Change of network.** When 18 of the last 20 circuits reached the timeout, the network has probably changed. The client empties the record and starts again at 60 seconds.
- **After a timeout** or a dead end (section Guards) the client draws a new exit and a new middle with the same constraints, and keeps its guard unless that is stuck. After 3 of either in a row for one request it waits 1 second, doubling up to 30 seconds. A circuit that first reaches its timeout and then turns out to be a dead end causes one new circuit and counts once here. When the guard becomes stuck, this wait ends, and the next circuit goes through the next guard at once.
- **A dead end drops nothing.** When 10 seconds have passed without the first EXTENDED, the client starts another circuit, but the first one stays usable until its own timeout. So this limit gives up no build that the 80th percentile would keep.
- **A failure is not a slow build.** A circuit that is refused or closed gives no time to the record.

The tests with the mock clock are `build_timeout_p80` and the cases for late circuits and for a change of network.

## Status conditions

The SDK reports these flags, whose numbers are in `docs/sdk/c-abi.md`:

| Flag | Set when |
|---|---|
| CONCENTRATED | the client's guard pool, its E pool or the Meet pool of its class is below the minimums or used without caps, or the E pair or set has a family twice or no backup. Under the test root with the day-1 topology it is always set |
| REGION_FALLBACK | E or the M of an open session comes from the nearest class and not from the requested one |
| G1_AVAILABLE | the pool from which M would be drawn for a session of the client's class, after the fallback of thin pools, meets the condition for G1 in `hub.md` |
| E_UNREACHABLE | 10 minutes have passed since the first round in which neither E nor its backup, or no member of the E set, served, and none has served since; or none can be used under the current consensus; or the exposure budget is spent and no counted relay serves |

`hub.md` owns the condition for G1: how diverse M's pool must be, and that a studio-run host refuses it. The condition gets no exception under the test network root. On the day-1 testnet, with 2 Meet relays, G1 is therefore not available, and tests of G1 use a mock directory with a full pool.

## Tests

P3-T4 builds the client and at least these tests, whose names are prefixes:

| Test | What it shows |
|---|---|
| `bootstrap_via_fallback_guard` | the first contact is one fallback entry, for the consensus and the microdescriptor set, and every later one is the client's guard, which is not in the fallback list |
| `refresh_from_own_guard` | a client that starts or wakes up with a sample and an expired pair contacts its guards and no fallback entry, however old the pair is, also while no guard answers and with a clock that is 36 days ahead; before the new pair it builds only 1-hop directory circuits; after HANDSHAKE_FAILED from its guards it uses the list, and keeps its sample |
| `guards_offline_adds_no_relay` | with 20 members and every path cut for 5 minutes, 1 hour and 1 day, in turn with and without a box beside the client that answers every datagram itself, also with a LINK_AUTH of its own identity: only the 3 guards in use are ever sent a datagram, a round begins 1 minute after the last one, and at most 1 minute after the paths are back the first relay asked is the primary, which then serves |
| `guards_refusing_use_backup` | the primary answers every CREATE with RESOURCE_LIMIT: circuits stand through the backup at once, and the primary is asked again after the waits of rule 1; when all 3 refuse for a day, no fourth relay is sent a datagram; when the primary stops refusing, new circuits go through it. The same with a guard that refuses the QUIC connection: with the primary answering RESOURCE_LIMIT and both backups refusing the connection, with all 3 refusing it while E answers, and with a device clock 31 days ahead, no fourth relay is sent a datagram in a day |
| `guards_dead_end_use_backup` | the primary answers CREATE and closes every EXTEND, or swallows it: after 3 dead ends with middles of 2 families the circuits stand through the backup, within 40 seconds of the first of the 3 CREATEs, both with an empty record of build times and with a timeout trained to 1.5 seconds; any number of dead ends with different middles of one family changes nothing; when all 3 guards do this for a day, no fourth relay is sent a datagram; when the primary extends again, new circuits go through it; a directory fetch through it works all the time |
| `guards_failed_add_one_member` | all 3 answer HANDSHAKE_FAILED, or 2 of them are dead and the third refuses: the fourth member is asked when 10 minutes have passed since the first failing round and not before, the fifth 10 minutes later; the same when the last circuit before that round was served just now, an hour ago or before a night in suspend; if one round of these 10 minutes has no answer, or if 11 minutes pass without a round, the time starts again; if the fourth member refuses, no fifth is asked; when the primary serves again, it carries the new circuits. The same with an expired pair, when all requests are directory circuits and the guards that answer close the CREATE with INTERNAL |
| `guards_dead_link_replaced` | a guard whose open link has died is reached over a new link in the same attempt, and no backup is asked |
| `first_contact_three_entries` | without a network, and on a path that lets datagrams out and drops every answer, a client asks the same 3 entries of the fallback list however long it runs, and over 10 restarts, also when it is stopped right after its first datagram; an entry that a newer list no longer has is replaced; with one entry that answers and serves an expired consensus it replaces dead entries and stops at 3 that have proved their identity, also after a restart; entries that refuse the connection are never replaced, also not after 10 restarts; with a clock 25 or 31 days ahead no more than 3 entries whose LINK_AUTH held, by the clock or not, are sent a datagram |
| `e_refused_uses_backup` | E answers every CREATE with REFUSED or RESOURCE_LIMIT: the join stands through the backup E and E keeps its place; when both refuse, the join ends with UNAVAILABLE, a later join asks both again, and after 24 hours the pair is the same; with a backup E that shares a family with a web guard in use, that guard is left out and no fourth member of the sample is sent a datagram. The same when both refuse the QUIC connection and the web guard answers |
| `e_dead_end_uses_backup` | E answers CREATE and closes the EXTEND to M, or swallows it: the join stands through the backup E, after 10 seconds at the latest plus the time of one build; after 3 such joins with Ms of 2 families E stands behind the backup, after 3 with one M or with Ms of one family it does not; when both come to dead ends, the join ends with CLOSED and the pair and its order stay, also after 24 hours |
| `e_failure_needs_network` | E and its backup are silent: with a web guard that answers, E_UNREACHABLE is set after 10 minutes and a new pair is drawn after 24 hours, both counted from the first failed round, also when the last join before it was days ago; with the web guard silent as well, E_UNREACHABLE is set and the pair stays. A join through E followed by 30 minutes on that circuit does not set E_UNREACHABLE |
| `e_not_in_consensus_counts_as_failed` | E leaves the consensus: the backup is used and E is sent nothing; both leave: E_UNREACHABLE at once, and a new pair when both were last usable 2 days ago, once in 30 days |
| `refresh_old_consensus_next_guard` | a refresh at a guard that still serves the client's own consensus keeps the valid pair and goes to the next guard in use, and circuits stay on the first; when all guards in use serve the old one, the client asks them again after the waiting times and contacts no other relay; a pair that expires while the client runs causes a fetch at once |
| `guard_sample_small_pool` | on the public network, 25 equal guards in 25 ASes and families give a sample of 20, and a new member when one expires; 10 relays in 10 families give E and a backup; 9 guards are refused |
| `path_constraints_family_subnet` | each rule for one path, with a family linked by a chain |
| `game_guard_not_web_guard` | the rule in both directions, also after the guard has changed |
| `backup_e_other_family` | the backup, and the narrowing under the test root |
| `caps_after_filtering` | the test vector, and that filters come before caps |
| `pool_too_small_refused` | both causes, the fallback, and no exception on the public network |
| `typed_rejection_reasons` | each `Rejection` |
| `build_timeout_p80` | section Build timeout |
