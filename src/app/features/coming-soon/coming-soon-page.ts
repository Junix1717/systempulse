import { Component, computed, inject } from '@angular/core';
import { toSignal } from '@angular/core/rxjs-interop';
import { ActivatedRoute } from '@angular/router';

import { SECTIONS } from '../../layout/sections';
import { PendingView } from '../../shared/components/pending-view';

/**
 * Página común de las secciones que no están en el MVP (GPU, Historial,
 * Diagnóstico y Alertas). La sección sale de `data.section` de la ruta.
 */
@Component({
  selector: 'sp-coming-soon-page',
  imports: [PendingView],
  template: `<sp-pending-view [title]="title()" [message]="message()" />`,
})
export class ComingSoonPage {
  private readonly data = toSignal(inject(ActivatedRoute).data);
  private readonly section = computed(() =>
    SECTIONS.find((s) => s.path === this.data()?.['section']),
  );

  protected readonly title = computed(() => this.section()?.label ?? 'Próximamente');
  protected readonly message = computed(() => {
    const comingIn = this.section()?.comingIn;
    return comingIn
      ? `Próximamente: esta sección llega en ${comingIn}. No forma parte del MVP (v0.1).`
      : 'Próximamente.';
  });
}
