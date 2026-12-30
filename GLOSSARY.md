# starlight

UWB positioning system for an ArduPilot drone. Base stations provide fixed
references; a mobile node determines its position and supplies it to the
flight controller.

## Devices

**base_station**:
A fixed UWB device at a known position, acting as a reference for DS-TWR
ranging and downlink TDoA.
_Avoid_: anchor, beacon

**mobile_node**:
A UWB device whose position is being determined, whether mounted on a drone or
used on a bench.
_Avoid_: drone, tag, rover, ranging unit

## Ranging exchange

**initiator**:
The device that starts a ranging exchange by sending the poll frame.

**responder**:
The device that answers an initiator's poll frame.

**ranging exchange**:
The ordered frame sequence between an initiator and a responder that yields
one range measurement.

**report frame**:
The final frame of the prototype ranging exchange, carrying the responder's
computed time-of-flight back to the initiator.

**range measurement**:
One estimated distance between two devices, derived from one ranging exchange.

**DS-TWR**:
Double-sided two-way ranging: a ranging exchange that measures round-trip
timing in both directions to reduce sensitivity to clock drift.

**antenna delay**:
A configurable timing correction for the path through each device's antenna
and RF front end.

## Positioning

**downlink TDoA**:
TDoA computed by a passive mobile node from arrival times of scheduled
base-station broadcasts. Base stations timestamp transmissions in common time;
the mobile node timestamps arrivals on its own clock. Also called reversed
TDoA.

**common time base**:
The time scale defined by the sync master's clock, into which synchronized base
stations convert their transmit timestamps.

**sync master**:
The base station whose clock defines the common time base and which broadcasts
periodic sync frames.

**sync frame**:
A broadcast from the sync master carrying its transmit timestamp in the common
time base; other base stations use it, with the known sync-master distance, to
estimate clock offset and skew.

**wireless synchronization**:
Estimating and tracking a base station's clock offset and skew relative to the
sync master from sync-frame timestamps and known base-station distance, without
a wired clock.

**TDoA**:
Time difference of arrival: multilateration from differences between signal
arrival times. In this project, downlink TDoA at the mobile node.

**flight trajectory**:
The path and timing a drone is intended to follow.
_Avoid_: flight pattern
