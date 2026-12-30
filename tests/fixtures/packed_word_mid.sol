// SPDX-License-Identifier: MIT
pragma solidity >=0.8.0;
// solc 0.8.20 --optimize --via-ir --no-cbor-metadata --bin-runtime

contract W {
    uint256 public data;
    uint256 public other;
    address public own;
    uint96 public bal;

    struct S {
        uint128 lo;
        uint128 hi;
        uint256 z;
    }
    mapping(address => S) public m;
    S[] public list;

    function setHigh(uint128 v) external {
        data = (data & type(uint128).max) | (uint256(v) << 128);
    }

    function setFlag(bool f) external {
        data = f ? data | (1 << 200) : data & ~(uint256(1) << 200);
    }

    function setMid(uint64 v) external {
        data = (data & ~(uint256(type(uint64).max) << 64)) | (uint256(v) << 64);
    }

    function setData(uint256 v) external {
        data = v;
    }

    function setOther(uint256 v) external {
        other = v;
    }

    function setBal(uint96 v) external {
        bal = v;
    }

    function setHi(address a, uint128 v) external {
        m[a].hi = v;
    }

    function pushHi(uint256 i, uint128 v) external {
        list[i].hi = v;
    }
}
