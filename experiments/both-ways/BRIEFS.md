# The three briefs

The words of a person, played by an AI. Both builds of a case get exactly this text and nothing more from the person.

## Case 1, count

I want to know how many things are in a store without printing them all. `minikv <dir> count` prints the number. `minikv <dir> count PREFIX` counts only the keys that start with PREFIX. For example, with milk, milkshake and eggs in the store, `count` prints 3 and `count milk` prints 2.

## Case 2, expiry

Some keys should go away by themselves after a while, like a login that is good for 30 minutes. When I put one, I say for how many seconds it should live: `minikv <dir> put K V ttl SECONDS`. After that time it is as if it had never been there, for every command. For example, after `put session anna ttl 1800`, `get session` prints anna for half an hour and then nothing. `load` takes the same line. It has to survive a crash like everything else, and a key that had ten minutes left before the crash still ends at the right moment. Stores that exist already must keep working.

## Case 3, repair

When a store is damaged, every command refuses to work, and I'm stuck. I want `minikv <dir> repair`. It saves every write up to the first one that can't be read, and after that the store works again. It prints `ok <number of the last write it kept>`. It must never destroy anything: the damaged files stay in the folder, under other names. On a store that is fine it changes nothing and prints `ok <last write>` too. For example, ten writes, then the seventh gets damaged on the disk: `repair` prints `ok 6`, and `get` and `put` work again.
