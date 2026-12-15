# @version ^0.3.3
owner: address
arr: DynArray[uint256, 10]
total: uint256

@external
def __init__():
    self.owner = msg.sender

@external
def push(x: uint256):
    self.arr.append(x)

@external
def bump():
    self.total += 1
