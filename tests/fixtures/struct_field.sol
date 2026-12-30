// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// `claim` rewrites the word that holds `stamp` and `owner` through masks. The field at byte 0 of
// that word ends where `owner` starts, at byte 8.
contract StructField {
    struct S {
        uint256 total;
        uint64 stamp;
        address owner;
    }

    bytes32 internal constant LOC = 0xa7a4b1f6a1fbb5c73ff3bda0c7a3a1c1f5b0c6e2f8b8d2a1e9c3b4d5e6f70800;

    function _s() private pure returns (S storage s) {
        assembly {
            s.slot := LOC
        }
    }

    function owner() external view returns (address) {
        return _s().owner;
    }

    function total() external view returns (uint256) {
        return _s().total;
    }

    function claim() external {
        S storage s = _s();
        require(s.stamp < block.timestamp);
        s.stamp = uint64(block.timestamp);
        s.owner = msg.sender;
    }
}
