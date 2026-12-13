// Panel de vista previa (Alt+P). La vista rápida (Espacio) está en componentes/VistaRapida.tsx.
import { montarContenido } from './componentes/Contenido';
import { iniciarVistaRapida, vistaRapida } from './componentes/VistaRapida';
import { bus, estado } from './estado';
import type { Panel } from './panel';
import { $, clasePrevia, el, escapar, fmtFecha, fmtTam, tipoLegible } from './util';

export { cerrarRapida, moverRapida, rapidaAbierta, vistaRapida } from './componentes/VistaRapida';

let desmontar: (() => void) | null = null;
let ultima = '';

export function pintarPrevia(p: Panel | null = estado.activo, forzar = false): void {
  if (!estado.ajustes.previa || !p) return;
  const c = $('#previa-cont');
  const sel = p.seleccionadas();
  const e = sel.length === 1 ? sel[0] : null;
  const clave = e ? `${e.ruta}|${e.tamano}|${e.modificado}` : '';
  // Sin cambios: no se vuelve a montar (un video o audio seguiría sonando).
  if (clave && clave === ultima && !forzar) return;
  ultima = clave;
  desmontar?.();
  desmontar = null;
  if (!e) {
    const tot = sel.reduce((s, x) => s + (x.tamano ?? 0), 0);
    c.innerHTML = `<div class="vacio-p">${sel.length ? `<div class="grande">📦</div>${sel.length} elementos<br><small>${fmtTam(tot)}</small>` : 'Selecciona un archivo para ver su vista previa'}</div>`;
    return;
  }
  c.innerHTML = `<div class="p-cont"></div><h4>${escapar(e.nombre)}</h4><dl>
    <dt>Tipo</dt><dd>${escapar(tipoLegible(e))}</dd>
    <dt>Tamaño</dt><dd>${e.tamano == null ? 'Calculando…' : fmtTam(e.tamano)}</dd>
    <dt>Modificado</dt><dd>${fmtFecha(e.modificado)}</dd>
    <dt>Ubicación</dt><dd class="ubic">${escapar(e.ruta)}</dd><dd id="p-dim" class="dim"></dd></dl>`;
  const cont = $('.p-cont', c);
  desmontar = montarContenido(cont, e, (t) => ($('#p-dim').textContent = t));
  if (clasePrevia(e) !== 'ninguna' && !e.es_dir) {
    const b = el('button', 'p-ampliar', '⤢');
    b.title = 'Vista rápida (Espacio)';
    b.onclick = () => vistaRapida(p, e.ruta);
    cont.append(b);
  }
}

export function iniciarPrevia(): void {
  bus.on('seleccion', (p) => p === estado.activo && pintarPrevia(p));
  bus.on('activo', (p) => pintarPrevia(p));
  iniciarVistaRapida($('#rapida'));
}
