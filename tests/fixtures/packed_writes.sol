// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// solc 0.8.30 --optimize --no-cbor-metadata --bin-runtime
//
// Writes to part of a word: a field of a mapped struct, and packed values set in place.
contract PackedWrites {
    struct O { address who; uint64 at; bool gone; }
    mapping(uint256 => O) private owners; // slot 0
    mapping(address => bool) private claimed; // slot 1
    string private uri; // slot 2
    bool private a; // slot 3, offset 0
    bool private b; // slot 3, offset 1

    function mint(uint256 id) external { owners[id].who = msg.sender; owners[id].at = uint64(block.timestamp); }
    function burn(uint256 id) external { owners[id].gone = true; }
    function claim() external { claimed[msg.sender] = true; }
    function setUri(string calldata v) external { uri = v; }
    function both() external { a = true; b = true; }
    function get(uint256 id) external view returns (address, uint64, bool, bool, bool, bool) {
        return (owners[id].who, owners[id].at, owners[id].gone, claimed[msg.sender], a, b);
    }
    function getUri() external view returns (string memory) { return uri; }
}
