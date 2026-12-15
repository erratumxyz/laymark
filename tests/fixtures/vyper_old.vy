# @version ^0.3.3
owner: public(address)
paused: public(bool)
total: public(uint256)
bal: public(HashMap[address, uint256])
allow: public(HashMap[address, HashMap[address, uint256]])
arr: public(DynArray[uint256, 10])
fixed: public(uint256[3])
flag: bool

@external
def __init__():
    self.owner = msg.sender

@external
@nonreentrant("lock")
def set_all(x: uint256, who: address):
    assert msg.sender == self.owner
    self.paused = not self.paused
    self.total += x
    self.bal[who] = x
    self.allow[who][msg.sender] = x
    self.arr.append(x)
    self.fixed[x % 3] = x
