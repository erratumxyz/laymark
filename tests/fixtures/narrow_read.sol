// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// `age` casts `stamp` down to 32 bits: the code masks the field to its 8 bytes first and to 4
// bytes after that. The field is 8 bytes wide.
contract NarrowRead {
    address private owner;
    uint64 private stamp;

    function age() external view returns (uint32) {
        return uint32(stamp);
    }

    function touch() external {
        require(msg.sender == owner);
        stamp = uint64(block.timestamp);
    }
}
