// Ventana para cambiar los atajos de teclado y ver los del modo Vim.
import { createMemo, createSignal, For, onCleanup, Show } from 'solid-js';
import { estado, guardarAjustes } from '../estado';
import { alCambiarAtajos, asignar, AYUDA_VIM, combinacion, listaComandos, personalizado, restablecer, teclasDe, type Comando } from '../atajos';
import { aviso } from '../ui';
import { abrirModal, BotonConfirmar, Dialogo } from './Dialogo';

/** Teclas que no se pueden asignar porque la ventana o el sistema las necesitan. */
const RESERVADAS = new Set(['Esc', 'Intro', 'Tab', 'Shift+Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Alt+F4', 'Ctrl+Alt+Supr']);

function Atajos(props: { cerrar: () => void }) {
  const [version, setVersion] = createSignal(0);
  onCleanup(alCambiarAtajos(() => setVersion((v) => v + 1)));
  const [filtro, setFiltro] = createSignal('');
  const [capturando, setCapturando] = createSignal<string | null>(null);
  const [vim, setVim] = createSignal(estado.ajustes.vim);

  const grupos = createMemo(() => {
    version();
    const f = filtro().toLowerCase();
    const m = new Map<string, Comando[]>();
    for (const c of listaComandos()) {
      if (f && !c.nombre.toLowerCase().includes(f) && !teclasDe(c.id).some((t) => t.toLowerCase().includes(f))) continue;
      m.set(c.grupo, [...(m.get(c.grupo) ?? []), c]);
    }
    return [...m];
  });

  const tecla = (e: KeyboardEvent) => {
    const id = capturando();
    if (!id || e.key === 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    const t = combinacion(e);
    if (!t) return;
    if (RESERVADAS.has(t)) return aviso(`${t} está reservada`, true);
    const actuales = teclasDe(id);
    const quitadas = asignar(id, actuales.includes(t) ? actuales : [...actuales, t]);
    if (quitadas.length) aviso(`${t} ya no hace «${quitadas.join('», «')}»`);
    setCapturando(null);
  };
  window.addEventListener('keydown', tecla, true);
  onCleanup(() => window.removeEventListener('keydown', tecla, true));

  const quitar = (c: Comando, t: string) => asignar(c.id, teclasDe(c.id).filter((x) => x !== t));
  const cambiarVim = (v: boolean) => {
    setVim(v);
    estado.ajustes.vim = v;
    guardarAjustes();
  };

  return (
    <Dialogo
      titulo="Atajos de teclado"
      ancho={820}
      alCerrar={props.cerrar}
      alEscape={() => (capturando() ? (setCapturando(null), true) : false)}
      pie={
        <>
          <span class="pie-info">Pulsa «+» y luego la combinación. Esc cancela.</span>
          <BotonConfirmar texto="Restablecer todos" accion={() => restablecer()} />
          <button onClick={props.cerrar}>Listo</button>
        </>
      }
    >
      <div class="fila-campos">
        <input class="filtro-b" placeholder="Buscar una acción o una tecla…" value={filtro()} onInput={(e) => setFiltro(e.currentTarget.value)} />
        <span class="flex" />
        <label class="casilla-l">
          <input type="checkbox" checked={vim()} onChange={(e) => cambiarVim(e.currentTarget.checked)} /> Modo Vim
        </label>
      </div>
      <Show when={vim()}>
        <div class="ayuda-vim">
          <For each={AYUDA_VIM}>{([t, d]) => <div><kbd>{t}</kbd> {d}</div>}</For>
        </div>
      </Show>
      <div class="lista-atajos">
        <For each={grupos()}>
          {([grupo, cmds]) => (
            <>
              <h4>{grupo}</h4>
              <For each={cmds}>
                {(c) => (
                  <div class="atajo" classList={{ capturando: capturando() === c.id }}>
                    <span class="nombre">{c.nombre}</span>
                    <span class="teclas">
                      <For each={(version(), teclasDe(c.id))}>
                        {(t) => (
                          <kbd>
                            {t}
                            <button class="quitar" title="Quitar este atajo" onClick={() => quitar(c, t)}>✕</button>
                          </kbd>
                        )}
                      </For>
                      <Show when={capturando() === c.id} fallback={<button class="sec mini" title="Añadir un atajo" onClick={() => setCapturando(c.id)}>+</button>}>
                        <span class="esperando">Pulsa una combinación…</span>
                      </Show>
                      <Show when={(version(), personalizado(c.id))}>
                        <button class="sec mini" title="Volver al atajo por defecto" onClick={() => restablecer(c.id)}>↺</button>
                      </Show>
                    </span>
                  </div>
                )}
              </For>
            </>
          )}
        </For>
      </div>
    </Dialogo>
  );
}

export function abrirAtajos(): void {
  abrirModal((cerrar) => <Atajos cerrar={cerrar} />);
}
