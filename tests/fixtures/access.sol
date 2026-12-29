// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// solc 0.8.30 --optimize --no-cbor-metadata --bin-runtime
//
// Readers and writers that are easy to lose: a string written through its length word, a packed
// field set in place, a value that is read only to be stored again, and a fixed array of which
// only some elements are named by the code.
contract Access {
    string private label; // slot 0
    uint128 private cap; // slot 1, offset 0
    bool private open; // slot 1, offset 16
    uint256 private total; // slot 2
    uint256 private last; // slot 3
    uint256[3] private tiers; // slots 4 to 6

    function setLabel(string calldata v) external { label = v; }
    function getLabel() external view returns (string memory) { return label; }
    function openUp() external { open = true; }
    function info() external view returns (uint128, bool) { return (cap, open); }
    function setCap(uint128 v) external { cap = v; }
    function add(uint256 v) external { total = total + v; }
    function keep() external { last = total; }
    function seen() external view returns (uint256) { return last; }
    function setTier(uint256 i, uint256 v) external { tiers[i] = v; }
    function firstTier() external view returns (uint256) { return tiers[0]; }
}
