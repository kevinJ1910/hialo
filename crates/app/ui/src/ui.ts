// Componentes pequeños de interfaz: avisos, menú contextual y diálogo de texto.
import { $, el, escapar } from './util';

let tAviso: number | undefined;
export function aviso(texto: string, error = false): void {
  const a = $('#aviso');
  a.textContent = texto;
  a.className = 'aviso' + (error ? ' error' : '');
  clearTimeout(tAviso);
  tAviso = window.setTimeout(() => a.classList.add('oculto'), error ? 5000 : 2800);
}

export type ItemMenu = { texto: string; accion: () => void; atajo?: string; peligro?: boolean; icono?: string } | '-';

export function menu(x: number, y: number, items: ItemMenu[]): void {
  const m = $('#menu');
  m.innerHTML = '';
  for (const it of items) {
    if (it === '-') {
      m.append(el('hr'));
      continue;
    }
    const d = el('div', 'item-menu' + (it.peligro ? ' peligro' : ''), `<span class="ic">${it.icono ?? ''}</span><span>${escapar(it.texto)}</span><kbd>${it.atajo ?? ''}</kbd>`);
    d.onclick = () => {
      cerrarMenu();
      it.accion();
    };
    m.append(d);
  }
  m.classList.remove('oculto');
  // offsetWidth/Height no se ven afectados por la animación de escala de entrada.
  const w = m.offsetWidth, h = Math.min(m.offsetHeight, innerHeight - 16);
  m.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`;
  m.style.top = `${Math.max(8, Math.min(y, innerHeight - h - 8))}px`;
}
export const cerrarMenu = (): void => $('#menu').classList.add('oculto');

/** Sustituto de `prompt` (no existe en WebView2). Devuelve null si se cancela. */
export function pedirTexto(titulo: string, valor: string, seleccionarHasta?: number): Promise<string | null> {
  return new Promise((res) => {
    const fondo = el('div', 'dialogo-fondo');
    const d = el('form', 'dialogo', `<h4>${escapar(titulo)}</h4><input spellcheck="false"><div class="botones"><button type="button" class="sec">Cancelar</button><button type="submit">Aceptar</button></div>`);
    fondo.append(d);
    document.body.append(fondo);
    const i = $<HTMLInputElement>('input', d);
    i.value = valor;
    i.focus();
    i.setSelectionRange(0, seleccionarHasta ?? valor.length);
    const fin = (v: string | null) => {
      fondo.remove();
      res(v);
    };
    d.onsubmit = (e) => {
      e.preventDefault();
      fin(i.value.trim() || null);
    };
    $<HTMLButtonElement>('.sec', d).onclick = () => fin(null);
    fondo.onpointerdown = (e) => e.target === fondo && fin(null);
    i.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') fin(null);
    };
  });
}
