// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// Two packed counters. Built with the IR pipeline, `inc` and `bump` load the word once, both to
/// read `n` and to write the counter back.
contract PackedRmw {
    uint8 n;
    uint8 m;

    function inc() external {
        n += 1;
    }

    function bump() external {
        m += n;
    }

    function set(uint8 x) external {
        n = x;
    }
}
