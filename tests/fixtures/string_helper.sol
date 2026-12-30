// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// From 0.8 the decode of a string length is a helper shared by every string: it halves the word
// and masks a short length with 0x7f, so no decode stands next to the slot.
contract StringHelper {
    string public name;
    address private owner;

    constructor() {
        owner = msg.sender;
    }

    function setName(string calldata n) external {
        require(msg.sender == owner);
        name = n;
    }
}
