# Use downlink TDoA with wireless base-station synchronization

The two-board DS-TWR prototype measures one range between a `base_station` and
a `mobile_node`. Positioning needs multiple fixed references, and multi-drone
operation makes mobile-initiated exchanges expensive: every mobile node spends
airtime and turnaround time on every base station, and mobile nodes must share
the channel with a medium-access scheme.

Uplink TDoA removes the turnaround exchanges but still has each mobile node
transmit, so channel load grows with the number of mobile nodes and arrival
timestamps must be collected from the base stations. Wired clock distribution
and GPS 1PPS are unattractive for freely placed indoor base stations, and the
ESP32-UWB boards do not expose the DW1000 SYNC pin.

Decision:

- Positioning uses **downlink TDoA** (reversed TDoA): base stations broadcast
  timestamped frames on a schedule; `mobile_node`s are passive receivers that
  timestamp arrivals and compute their own position. Mobile nodes do not
  transmit for positioning, so channel airtime depends only on the base
  stations, not on the number of mobile nodes.
- Base stations are **wirelessly synchronized**. One base station is the
  **sync master**; its clock defines the common time base. It broadcasts
  periodic sync frames. Every other base station estimates its clock offset and
  skew relative to the common time base from sync-frame arrival timestamps and
  the known geometric delay from the sync master, using its surveyed position,
  and converts its own transmit timestamps into the common time base.
- Base-station broadcasts run in a scheduled (TDMA) superframe so frames do not
  overlap at mobile-node receivers, with sync frames scheduled alongside the
  broadcast slots. Each broadcast carries the base-station identity, sequence,
  and transmit timestamp in the common time base.
- A mobile node cancels its own clock offset in TDoA differences and tracks its
  clock skew relative to the common time base. It solves hyperbolic
  multilateration locally from at least four non-coplanar base stations for 3D
  positioning, with more base stations optionally used for robustness.
- Base-station antenna phase centers are positioned in one common 3D coordinate
  frame known to both the sync filter (master-to-base-station distances) and
  the mobile-node solver. Transforming that frame into the flight controller's
  local frame is a separate alignment problem.
- The existing asymmetric DS-TWR exchange remains as a bench calibration and
  ground-truth mode; it is not the positioning path.

Consequences:

- Base-station sync error, base-station survey error, and mobile-node clock
  skew all enter the position error budget directly; sub-nanosecond timing is
  roughly 300 mm of range-difference error, so sync residuals and survey
  accuracy must be validated before expecting centimetre-level positioning.
- The channel can support many passive mobile nodes, but all users share the
  base-station broadcast rate; per-mobile update rates are not independently
  scheduled.
- New hardware-independent TDoA timing, clock-estimation, and solver code is
  required; per ADR 0001 this belongs in a separate `tdoa` crate.
- The wireless-sync design removes the need for wired clock distribution or
  GNSS timing at base stations, at the cost of continuous sync tracking and
  master-loss handling.

This record supersedes ADR 0002's assumption that TDoA work is deferred; the
DS-TWR exchange described in ADR 0002 remains the bench baseline.
