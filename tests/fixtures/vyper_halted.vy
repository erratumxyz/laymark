# @version ^0.3.3
halted: public(bool)
owner: address
total: uint256

@external
def __init__():
    self.owner = msg.sender

@external
def halt():
    assert not self.halted
    self.halted = True

@external
def start():
    self.halted = False

@external
def bump():
    self.total += 1
