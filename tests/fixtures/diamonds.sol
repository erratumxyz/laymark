// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

// Two of the layouts the reference diamonds keep at `diamond.standard.diamond.storage`.

/// Diamond-3: the selectors are an array.
contract SelectorArray {
    struct DiamondStorage {
        mapping(bytes4 => bytes32) facetAddressAndSelectorPosition;
        bytes4[] selectors;
        mapping(bytes4 => bool) supportedInterfaces;
        address contractOwner;
    }

    function ds() private pure returns (DiamondStorage storage s) {
        bytes32 p = keccak256("diamond.standard.diamond.storage");
        assembly {
            s.slot := p
        }
    }

    function transferOwnership(address o) external {
        require(msg.sender == ds().contractOwner);
        ds().contractOwner = o;
    }

    function owner() external view returns (address) {
        return ds().contractOwner;
    }

    function facetAddress(bytes4 sel) external view returns (address) {
        return address(bytes20(ds().facetAddressAndSelectorPosition[sel]));
    }

    function functionSelectors() external view returns (bytes4[] memory) {
        return ds().selectors;
    }

    function supportsInterface(bytes4 id) external view returns (bool) {
        return ds().supportedInterfaces[id];
    }

    function setInterface(bytes4 id, bool on) external {
        require(msg.sender == ds().contractOwner);
        ds().supportedInterfaces[id] = on;
    }
}

/// Diamond-2: the selectors are eight to a word, with a 16-bit count.
contract SelectorSlots {
    struct DiamondStorage {
        mapping(bytes4 => bytes32) facets;
        mapping(uint256 => bytes32) selectorSlots;
        uint16 selectorCount;
        mapping(bytes4 => bool) supportedInterfaces;
        address contractOwner;
    }

    function ds() private pure returns (DiamondStorage storage s) {
        bytes32 p = keccak256("diamond.standard.diamond.storage");
        assembly {
            s.slot := p
        }
    }

    function transferOwnership(address o) external {
        require(msg.sender == ds().contractOwner);
        ds().contractOwner = o;
    }

    function owner() external view returns (address) {
        return ds().contractOwner;
    }

    function facetAddress(bytes4 sel) external view returns (address) {
        return address(bytes20(ds().facets[sel]));
    }

    function selectorAt(uint256 i) external view returns (bytes32) {
        require(i < ds().selectorCount);
        return ds().selectorSlots[i / 8];
    }

    function supportsInterface(bytes4 id) external view returns (bool) {
        return ds().supportedInterfaces[id];
    }

    function setInterface(bytes4 id, bool on) external {
        require(msg.sender == ds().contractOwner);
        ds().supportedInterfaces[id] = on;
    }
}
