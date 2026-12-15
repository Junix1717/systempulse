import type { Snapshot } from '../generated/Snapshot';
import type { StaticInfo } from '../generated/StaticInfo';

// Datos de prueba para las pruebas unitarias con `mockIPC`. Solo los importan
// archivos `.spec.ts`: la app nunca usa datos simulados (regla 7 del brief).

export const TEST_STATIC_INFO: StaticInfo = {
  cpuModel: 'CPU de prueba',
  physicalCores: 2,
  logicalCores: 4,
  baseFreqMhz: 2000,
  perCoreBaseMhz: [2000, 2000, 1500, 1500],
  osVersion: 'Windows de prueba',
  hostname: 'equipo-de-prueba',
  totalMemoryBytes: 8 * 1024 ** 3,
  bootTimeMs: 0,
};

export function testSnapshot(totalPct: number | null, tsMs = 0): Snapshot {
  return {
    tsMs,
    cpu: {
      totalPct,
      totalSource: totalPct == null ? null : 'pdh',
      perCorePct: [],
      nominalFreqMhz: null,
      effectiveFreqMhz: null,
    },
    memory: {
      totalBytes: 0,
      availableBytes: 0,
      usedBytes: 0,
      commitUsedBytes: 0,
      commitLimitBytes: 0,
      pagefileUsedBytes: null,
      pagefileTotalBytes: null,
    },
    disks: [],
    networks: [],
    processes: null,
  };
}
