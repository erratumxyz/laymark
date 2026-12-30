// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// A fixed array of one-slot structs.
contract Pairs {
    struct Pair {
        uint128 a;
        uint128 b;
    }

    Pair[4] pairs;

    function setA(uint256 i, uint128 v) external {
        pairs[i].a = v;
    }

    function setB(uint256 i, uint128 v) external {
        pairs[i].b = v;
    }

    function getA(uint256 i) external view returns (uint128) {
        return pairs[i].a;
    }

    function getB(uint256 i) external view returns (uint128) {
        return pairs[i].b;
    }
}
