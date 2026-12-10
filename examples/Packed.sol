// SPDX-License-Identifier: MIT
pragma solidity 0.8.27;
contract Packed {
    address public owner;
    bool public paused;
    uint64 public stamp;
    uint256 public total;
    mapping(address => uint256) public balanceOf;
    uint256[] public list;
    function set(address to, uint256 v) external {
        require(msg.sender == owner);
        paused = !paused;
        stamp = uint64(block.timestamp);
        total += v;
        balanceOf[to] = v;
        list.push(v);
    }
}
