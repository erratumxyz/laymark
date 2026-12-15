# @version ^0.2.16
owner: public(address)
paused: public(bool)
total: public(uint256)
bal: public(HashMap[address, uint256])
allow: public(HashMap[address, HashMap[address, uint256]])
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
    self.fixed[x % 3] = x
