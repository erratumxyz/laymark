// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// `touch` loads the whole slot, masks `stamp` out, ORs the new value in and stores the word back.
// The loaded word is not a uint256 that shares the slot with `stamp`. `admin` is never read at
// runtime.
contract WordRewrite {
    address private admin;
    uint64 public stamp;

    constructor() {
        admin = msg.sender;
    }

    function touch() external {
        stamp = uint64(block.timestamp);
    }
}
