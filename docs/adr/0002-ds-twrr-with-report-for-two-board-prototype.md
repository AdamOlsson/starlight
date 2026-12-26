# Use asymmetric DS-TWR with a result report for the two-board prototype

Two free-running boards cannot perform TDoA without synchronized base
stations, so the prototype uses asymmetric DS-TWR over IEEE 802.15.4 frames.
The `mobile_node` initiates (`poll`, `final`) and the `base_station`
responds (`response`, `report`). The fourth `report` frame exists because a
three-message asymmetric DS-TWR exchange lets only the responder compute the
result; the report carries the responder's ToF back to the initiating
`mobile_node`, which prints the canonical range measurement. TDoA remains the
long-term positioning method.
