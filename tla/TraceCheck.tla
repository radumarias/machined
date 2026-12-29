----------------------------- MODULE TraceCheck -----------------------------
\* Is every step the real code took a step the model allows?
\*
\* `TraceData.tla` holds what simulated clusters of real `Node`s did: one record for each
\* event, with the message that came in, the messages that went out and the node's
\* state afterwards. This module replays each event in the model and compares.
\* TLC stops at the first event the model does not allow.
EXTENDS RaftLite, TraceData

VARIABLES run, i
tvars == <<vars, run, i>>

T == Traces[run]
Out(e) == {e.out[k] : k \in 1..Len(e.out)}

Expected(e) ==
    LET s == State(e.n) IN
    CASE e.ev = "campaign"  -> IF s.role = "Leader" THEN [s |-> s, out |-> {}] ELSE DoCampaign(e.n, s)
      [] e.ev = "recv"      -> DoReceive(e.n, s, e.m)
      [] e.ev = "propose"   -> [s |-> DoPropose(e.n, s), out |-> {}]
      [] e.ev = "heartbeat" -> [s |-> s, out |-> {}]
      [] e.ev = "crash"     -> [s |-> DoCrash(s), out |-> {}]

SameState(e, s) ==
    /\ e.term = s.term /\ e.vote = s.vote /\ e.role = s.role
    /\ e.log = s.log /\ e.commit = s.commit

\* A node may send fewer messages than the model, as if some got lost, but no other ones.
SentOnly(e, r) == \A m \in Out(e) : m \in r.out \/ LegalAppend(e.n, r.s, m)

Allowed(e) == LET r == Expected(e) IN SameState(e, r.s) /\ SentOnly(e, r)

TraceInit == Init /\ run \in 1..Len(Traces) /\ i = 1
TraceNext ==
    /\ i <= Len(T)
    /\ LET e == T[i] IN
         /\ Assert(Allowed(e), <<"The model does not allow this step. Seed", Seeds[run], "event", i, e,
                                 "the model expects", Expected(e)>>)
         /\ Become(e.n, Expected(e).s)
         /\ msgs' = {}   \* the simulation keeps the mail
    /\ i' = i + 1
    /\ UNCHANGED <<run, crashes>>
TraceSpec == TraceInit /\ [][TraceNext]_tvars
=============================================================================
