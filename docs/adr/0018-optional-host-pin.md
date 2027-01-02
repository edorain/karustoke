# 0018: Optional host PIN

Status: Accepted · 2027-01-02 · Requested by the human. Amends [ADR 0015](0015-session-invitation-authority.md).
Date: 2027-01-02

## Context

Under D1 (ADR 0015) any participant admitted by the invitation may open Host controls from the Session sheet, with no PIN or approval. On 2027-01-02 the human asked: "Let make host PIN optional, if the PIN is specified, then pressing that button requires PIN input." With no PIN, nothing changes.

## Options

1. A PIN checked only on the phone: easy, but anyone could open `/host` directly, so it protects nothing.
2. A PIN checked by the server when the LAN Host page connects, remembered per participant for the running session: the phone asks once; reconnects, reloads and second tabs keep Host; a restart asks again, as it asks for a new invitation.
3. The first host approves each new host: stronger, but needs a host awake and watching, and more screens.

## Decision

Option 2.

- `KARAOKE_HOST_PIN` in `.env` sets the PIN: 4 to 12 digits. Empty or unset means no PIN, exactly as before. Anything else stops the server at startup with a clear error.
- With a PIN, Show Host controls on the guest page asks the server (`POST /host/access`). A phone that has not entered the PIN this session gets a PIN sheet; the right PIN opens the Host page.
- The server decides. `/host/ws` on the LAN grants Host only to a participant the actor unlocked with the right PIN during this server session; anyone else joins as a guest, and the Host page sends them back to the guest page. `/ws` and all host-only command checks are unchanged.
- The server remembers the unlocked participant, not the phone: the PIN itself is never stored in the browser. A restart forgets every unlock, with every participant.
- Five wrong PINs in a row, from any phone, pause PIN entry for 60 seconds, for everyone, even with the right PIN. The pause is shared because the invitation lets anyone make new identities, so a per-phone count would not slow guessing. The right PIN resets the count.
- The loopback Host controls on the server machine (`http://127.0.0.1:8788/`, the TV routes and the TV Exit) never ask for the PIN. Whoever sits at that machine already controls the server and its `.env`.
- `POST /host/access` checks the Host and Origin headers, so another site cannot try PINs through a visitor's browser, and it requires an admitted participant token. The PIN is compared without an early exit and never logged; its debug output is redacted.
- The sheet's lines go through the phone lookup, so the wording file can change them (WRD01), and they have Chinese. Open Host controls is dimmed until 4 digits are typed, under the UI rule for a button that acts on something not yet there.

## Consequences

- A household that wants the old behaviour sets nothing.
- With a PIN, sharing the invitation shares guest access only; Host needs the PIN too.
- A guest who keeps guessing can keep PIN entry paused. The host then opens the loopback Host controls on the server machine, or restarts the server. Recorded as acceptable for a home LAN.
- The LAN still uses plain HTTP (ADR 0015), so the PIN crosses the LAN unencrypted, like the invitation. It assumes a trusted network.
- A participant who entered the PIN keeps Host on every tab and reconnect until restart, even after Return to Guest mode.

## Verification

- VERIFIED: config parsing, the actor gate (unlock, per-participant, pause and reset), `POST /host/access` answers and refusals, and the LAN `/host/ws` role before and after the PIN, by Rust tests run locally. The sheet's answer handling by node tests.
- UNVERIFIED locally: the Chromium check (`tests/host-pin.mjs`, run in CI), physical phones.
