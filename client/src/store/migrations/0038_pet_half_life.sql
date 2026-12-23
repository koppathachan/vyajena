-- activity-pet: The pet is not left hungry by the old drain (change
-- `daily-use-fixes`). The old fixed drain emptied the bucket under normal use;
-- start such a bucket again at the starting fullness (INITIAL_FULLNESS).
UPDATE pet_state SET fullness = 0.5 WHERE fullness < 0.5;
