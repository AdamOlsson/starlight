# Next steps: downlink TDoA and wireless sync

Decisions are recorded in ADR 0003. The goal is passive `mobile_node`s
computing 3D position from scheduled broadcasts of wirelessly synchronized
`base_station`s. Order below is dependency order; hardware orders and surveying
can run in parallel with host work where noted.

## Phase 1 — Host model and math (no new hardware)

1. **Fix the simulator airtime model.**
   `crates/sim` currently charges `AIRTIME_UNITS_PER_BYTE` with no preamble.
   Model preamble/SFD/PHY header/data/CRC for the radio profile (64 MHz PRF,
   6.8 Mbps, 128 preamble, PAC 8) plus slot guard time. Re-check update-rate and
   duty-cycle numbers before capacity tests.
2. **Model clocks and downlink timing in `sim`.**
   Add a sync master, slave base stations with clock offset, skew (ppm), and
   drift; periodic sync frames; sync timestamp noise; survey-distance error;
   mobile-node clock offset and skew; scheduled base-station broadcast slots.
   Use this to validate the clock filter and error budgets.
3. **Create the hardware-independent `tdoa` crate** (per ADR 0001).
   - Downlink frame/protocol types: sync frame, base-station broadcast frame
     (identity, sequence, common-time TX timestamp), mobile receive path.
   - Clock estimator for base stations (offset + skew tracking from sync
     frames and known master-to-base-station distance).
   - Mobile-node clock-skew handling (track skew; offset cancels in TDoA).
   - Hyperbolic TDoA solver for 3D with ≥4 non-coplanar base stations,
     including residual/outlier rejection.
   - Unit/integration tests for geometry/GDOP, survey error, sync residual,
     mobile skew, slot spacing, lost sync, and 40-bit counter wrap.
4. **Replace the two-node sim scenario** with at least 4 base stations plus
   one passive mobile node; validate the accuracy budget against the chosen
   target and decide superframe cadence, slot spacing, and broadcast rate.

## Phase 2 — Two-board bench validation (existing hardware)

1. **Prove wireless sync on two boards.** One board is sync master, the other a
   slave base station. Broadcast sync frames, estimate offset and skew, and log
   regression residuals over minutes plus holdover with sync disabled. Handle
   the DW1000 delayed-TX 512-unit grid, antenna delay, and 40-bit wrap.
2. **Prove a timestamped broadcast.** Base station sends a broadcast carrying
   its actual common-time TX timestamp; a passive receiver records arrival
   timestamps. Compare against known separation and DS-TWR measurements as
   ground truth.
3. **Measure achievable sync residual and drift** and confirm the sub-nanosecond
   budget needed for the desired position accuracy. If not achievable, revisit
   sync cadence/slot placement before building the array.

## Phase 3 — Base-station array and survey

1. **Obtain more boards.** Current hardware is two boards. Minimum for 3D is
   four `base_station`s plus one `mobile_node` (five total, so at least three
   more boards); order four if a spare/extra mobile node is wanted. Ordering can
   overlap with Phases 1–2.
2. **Choose placement and survey positions.** Measure base-station antenna
   phase centers in one common 3D frame to the accuracy required by the tag
   accuracy target (see ADR 0003); ensure non-coplanar geometry and height
   spread for vertical accuracy. Record master-to-slave distances for the sync
   filter.
3. **Fix deployment configuration.** Base-station roles (sync master vs slave),
   identities, positions, TDMA superframe slots, sync cadence, and how mobile
   nodes learn base-station positions/schedule. Keep the DS-TWR mode available
   for calibration and ground truth.

## Phase 4 — Array and tag bring-up

1. Flash four base stations and a passive mobile node; verify all base
   stations track sync and stay in their broadcast slots.
2. Measure positions at surveyed ground-truth points and against DS-TWR
   baselines; calibrate per-base-station delay constants; check temperature
   drift and holdover.
3. Test failure modes: missed sync frames, lost sync, master failure/backup,
   NLOS/multipath, and drone-body effects. Verify 3D accuracy across the
   intended flight volume (including height coverage and GDOP).

## Phase 5 — Flight integration and multi-drone checks

1. Transform solved position from the base-station frame into the flight
   controller's local frame (origin and yaw alignment) and feed ArduPilot
   external navigation; validate on bench/SITL before flight.
2. Confirm multi-mobile-node scaling: passive mobile nodes add no uplink
   airtime; verify receiver behavior and update rate with multiple tags
   listening, and verify base-station broadcast capacity is independent of tag
   count.

## Open decisions to settle during Phase 1–2

- Target position accuracy (drives survey accuracy and sync residual budget).
- Base-station count/placement (4 minimum for 3D; 5+ for redundancy) and
  coordinate-frame origin/yaw alignment method.
- Mobile-node skew estimation method and update rate.
- Superframe layout, sync cadence, guard times, and master-failure/backup
  policy.
- How base-station positions and schedule are provisioned or broadcast.
- Whether `tdoa` replaces the DS-TWR framing entirely or coexists as a separate
  calibration/bench protocol.
