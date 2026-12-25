import { InjectionToken } from '@angular/core';
import { LineChart } from 'echarts/charts';
import { DataZoomInsideComponent, GridComponent, TooltipComponent } from 'echarts/components';
import { init, use } from 'echarts/core';
import { CanvasRenderer } from 'echarts/renderers';

// Único sitio que importa ECharts. Importación modular: solo entra en el build
// lo que se registra aquí.
use([LineChart, DataZoomInsideComponent, GridComponent, TooltipComponent, CanvasRenderer]);

export type { ECharts, EChartsCoreOption } from 'echarts/core';

/** Crea una instancia de ECharts; las pruebas la sustituyen (jsdom no tiene canvas). */
export const CHART_INIT = new InjectionToken('CHART_INIT', { factory: () => init });
