# @version ^0.3.3
owner: public(address)
paused: public(bool)
killed: bool
total: public(uint256)

@external
def pause():
    assert not self.paused
    self.paused = True

@external
def unpause():
    self.paused = False

@external
def kill():
    assert not self.killed
    self.killed = True

@external
def revive():
    self.killed = False
