# Heart

## Specifications

- Start with 10 normal beats
- Never two pauses consecutively
  - Pause in period `n` => period `n+1` must be a beat
- Pacemaker (PM) impulse outside tolerance => dead
- Before a change in amplitude direction, >= 2 beats must have exactly the same
amplitude

## Limit values

- Frequency change: <= 3 bpm/be at ~ max. dT +-48 ms
- Amplitude change: <= 0.1 V/beat

## Response to pacemaker (PM)

- Impulse > dT 110 ms => dead
- Amplitude deviation > dV |0.15 V| => dead
