# Choices the agents made

What a contract left open and an agent decided on its own, with the reason. A person can overrule each of them.

| Where | Choice | Reason |
|---|---|---|
| [N5](../human/contracts/node.md#n5), issue 12 | "A few more" is up to 6 connections beyond the limit, that haven't said yet who they are. 3 may stay, for 100 ms at most, and the other 3 are on their way out | Whether a connection is a node's shows only in its first line, and that arrives at once |
| [N5](../human/contracts/node.md#n5), issue 12 | A client beyond the limit is closed at its first line, without an answer, or after 100 ms if it says nothing | The same. This is what "right away" means here |
| [N5](../human/contracts/node.md#n5), issue 12 | When the 3 are taken, the oldest has to go and not the newest | Otherwise connections that say nothing and keep coming kept a node out for over 5 seconds |
