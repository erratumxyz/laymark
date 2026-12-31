// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// Copying a packed array clears the unused end of its last word. Via-IR reaches that word as
// `keccak256(0) - 1 + length`, so the code holds `keccak256(0) - 1`, which is not a variable.
contract ArrayCopy {
    uint16[] private rates;

    function set(uint16[] calldata r) external {
        rates = r;
    }
}
