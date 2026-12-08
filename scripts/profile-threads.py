#!/usr/bin/env python3
"""Reparte el consumo de un proceso por hilo: CPU (% de un núcleo) y cambios de contexto por
segundo (despertares). Sin herramientas externas: lee /proc/PID/task/*.

Uso:  scripts/profile-threads.py PID [SEGUNDOS=60]

Los "despertares" cuentan lo que más pesa en batería: un hilo que despierta mucho impide que la
CPU entre en reposo profundo aunque casi no gaste CPU.
"""
import os
import sys
import time


def snapshot(pid):
    out = {}
    for tid in os.listdir(f"/proc/{pid}/task"):
        try:
            with open(f"/proc/{pid}/task/{tid}/stat") as f:
                st = f.read()
            name = st[st.index("(") + 1 : st.rindex(")")]
            fields = st[st.rindex(")") + 2 :].split()
            ticks = int(fields[11]) + int(fields[12])  # utime + stime
            vol = inv = 0
            with open(f"/proc/{pid}/task/{tid}/status") as f:
                for line in f:
                    if line.startswith("voluntary_ctxt_switches"):
                        vol = int(line.split()[1])
                    elif line.startswith("nonvoluntary_ctxt_switches"):
                        inv = int(line.split()[1])
            out[tid] = (name, ticks, vol, inv)
        except OSError:
            pass  # el hilo terminó
    return out


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    pid = int(sys.argv[1])
    secs = float(sys.argv[2]) if len(sys.argv) > 2 else 60.0
    clk = os.sysconf("SC_CLK_TCK")

    before = snapshot(pid)
    t0 = time.time()
    time.sleep(secs)
    after = snapshot(pid)
    dt = time.time() - t0

    rows = []
    for tid, (name, ticks, vol, inv) in after.items():
        _, ticks0, vol0, inv0 = before.get(tid, (name, 0, 0, 0))
        rows.append(
            (name, (ticks - ticks0) / clk / dt * 100, (vol - vol0) / dt, (inv - inv0) / dt)
        )
    rows.sort(key=lambda r: -r[1])
    print(f"{'hilo':<22}{'CPU %':>8}{'despertares/s':>16}{'involunt./s':>13}")
    for name, cpu, vol, inv in rows:
        print(f"{name:<22}{cpu:>8.2f}{vol:>16.1f}{inv:>13.1f}")
    print(
        f"{'TOTAL':<22}{sum(r[1] for r in rows):>8.2f}"
        f"{sum(r[2] for r in rows):>16.1f}{sum(r[3] for r in rows):>13.1f}   ({dt:.0f} s)"
    )


if __name__ == "__main__":
    main()
