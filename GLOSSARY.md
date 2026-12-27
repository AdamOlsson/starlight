# starlight

UWB positioning system for an ArduPilot drone. Base stations provide fixed
references; a mobile node determines its position and supplies it to the
flight controller.

## Devices

**base_station**:
A fixed UWB device at a known position, acting as a reference for ranging and
later TDoA.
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

**TDoA**:
Time difference of arrival: multilateration from differences between arrival
times at synchronized base stations.

**flight trajectory**:
The path and timing a drone is intended to follow.
_Avoid_: flight pattern
