// SPDX-License-Identifier: MIT
pragma solidity >=0.8.0;

// solc 0.8.30 --optimize --no-cbor-metadata --bin-runtime
// Also built with solc 0.8.20 --optimize --via-ir.

contract Flag {
    uint256 public data;
    uint256 public o;

    function setAll(uint256 v) external {
        data = v;
    }

    function setO(uint256 v) external {
        o = v;
    }

    function pause(bool f) external {
        data = f ? data | (1 << 200) : data & ~(uint256(1) << 200);
    }

    function clear() external {
        data &= ~(uint256(0xff) << 200);
    }
}
