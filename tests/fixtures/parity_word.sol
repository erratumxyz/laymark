// SPDX-License-Identifier: MIT
pragma solidity 0.6.12;

// `touch` tests the low bit of `nonce`, as the length decode of a string does with its slot. Only
// `name` has the decode's `(word & (0x100 * iszero(word & 1) - 1)) / 2`, so `nonce` is a number.
contract ParityWord {
    string public name;
    address private owner;
    uint256 private total;
    uint256 private nonce;

    constructor() public {
        owner = msg.sender;
    }

    function setName(string calldata n) external {
        require(msg.sender == owner);
        name = n;
    }

    function touch() external {
        require(nonce & 1 == 1);
        nonce += 2;
    }

    function add(uint256 v) external {
        total += v;
    }

    function sum() external view returns (uint256) {
        return total;
    }
}
