// Herramientas para desarrolladores: diff rápido de Git, menú de la rama, «Abrir en mi editor» y
// limpieza de carpetas regenerables de proyectos (node_modules, target…), que va a la papelera.
import { createMemo, createSignal, For, Show } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import { api } from '../api';
import type { Panel } from '../panel';
import type { AvanceProyectos, CambioGit, DiffGit, Proyecto, TipoProyecto } from '../tipos';
import { aviso, menu } from '../ui';
import { escapar, fmtFecha, fmtTam } from '../util';
import { abrirModal, Dialogo } from './Dialogo';
import { abrirTerminal } from './Terminal';

/** Archivos que delatan un proyecto: solo entonces se pregunta a Rust por él. */
export const MARCADORES_PROYECTO = new Set([
  'package.json', 'Cargo.toml', 'pyproject.toml', 'requirements.txt', 'setup.py', 'setup.cfg', 'Pipfile',
  'pom.xml', 'build.gradle', 'build.gradle.kts', 'settings.gradle', 'settings.gradle.kts', 'pubspec.yaml', 'go.mod',
]);

export const LETRA_GIT: Record<CambioGit, string> = {
  modificado: 'M', nuevo: 'A', sin_seguimiento: 'U', eliminado: 'D', renombrado: 'R', conflicto: '!', ignorado: '',
};
export const NOMBRE_CAMBIO: Record<CambioGit, string> = {
  modificado: 'Modificado', nuevo: 'Añadido al índice', sin_seguimiento: 'Sin seguimiento (nuevo)', eliminado: 'Eliminado',
  renombrado: 'Renombrado', conflicto: 'Conflicto sin resolver', ignorado: 'Ignorado por .gitignore',
};
export const NOMBRE_TIPO: Record<TipoProyecto, string> = { node: 'Node', rust: 'Rust', python: 'Python', java: 'Java', dot_net: '.NET', flutter: 'Flutter', go: 'Go' };

const virtual = (r: string) => r.startsWith('marca:');

// ---------------------------------------------------------------- editor externo
export async function abrirEnEditor(rutas: string[]): Promise<void> {
  const validas = rutas.filter((r) => !virtual(r));
  if (!validas.length) return;
  try {
    const editor = await api.abrirEnEditor(validas);
    aviso(`Abierto en ${editor || 'el editor'}`);
  } catch (e) {
    aviso(String(e), true);
  }
}

// ---------------------------------------------------------------- rama
export function menuRama(p: Panel, x: number, y: number): void {
  const g = p.git;
  if (!g) return;
  menu(x, y, [
    { texto: 'Ir a la raíz del repositorio', icono: '⎇', accion: () => void p.ir(g.raiz) },
    { texto: 'Abrir terminal en la raíz', icono: '>_', accion: () => abrirTerminal(g.raiz) },
    { texto: 'Abrir el repositorio en mi editor', icono: '✎', accion: () => void abrirEnEditor([g.raiz]) },
    { texto: `Copiar «${g.rama}»`, icono: '⧉', accion: () => void navigator.clipboard?.writeText(g.rama) },
  ]);
}

// ---------------------------------------------------------------- diff
/** Diff unificado a HTML con una clase por tipo de línea (el texto se escapa). */
export function diffHtml(texto: string): string {
  return texto
    .split('\n')
    .map((l) => {
      const c = l.startsWith('@@') ? 'd-hunk' : /^(diff |index |--- |\+\+\+ |new file|deleted file|similarity|rename )/.test(l) ? 'd-cab' : l[0] === '+' ? 'd-mas' : l[0] === '-' ? 'd-menos' : 'd-ctx';
      return `<span class="${c}">${escapar(l) || ' '}</span>`;
    })
    .join('');
}

function Diff(props: { ruta: string; cerrar: () => void }) {
  const [d, setD] = createSignal<DiffGit | null>(null);
  const [error, setError] = createSignal('');
  api.diffGit(props.ruta).then(setD, (e) => setError(String(e)));
  return (
    <Dialogo titulo={`Cambios en ${props.ruta.split(/[\\/]/).pop()}`} ancho={980} alCerrar={props.cerrar}>
      <Show when={error()}>
        <div class="aviso-error">{error()}</div>
      </Show>
      <Show when={d()} fallback={!error() && <div class="progreso-caja"><div class="giro" />Calculando diferencias…</div>}>
        {(x) => (
          <>
            <div class="fila-campos">
              <span class="ruta-txt" title={props.ruta}>{props.ruta}</span>
              <span class="d-resumen"><b class="d-mas">+{x().agregadas}</b> <b class="d-menos">−{x().quitadas}</b></span>
              <button class="sec" onClick={() => void abrirEnEditor([props.ruta])}>Abrir en mi editor</button>
            </div>
            <Show when={!x().binario} fallback={<div class="vacio-p">Archivo binario: no se muestra el diff.</div>}>
              <Show when={x().texto} fallback={<div class="vacio-p">Sin cambios respecto al último commit.</div>}>
                <pre class="diff" innerHTML={diffHtml(x().texto)} />
              </Show>
              <Show when={x().truncado}><small>El diff es muy grande: se muestra solo el principio.</small></Show>
            </Show>
          </>
        )}
      </Show>
    </Dialogo>
  );
}

export function abrirDiff(ruta: string): void {
  abrirModal((cerrar) => <Diff ruta={ruta} cerrar={cerrar} />);
}

// ---------------------------------------------------------------- limpieza de proyectos
interface Fila {
  p: Proyecto;
  marcadas: Set<string>;
}

const hace = (ms: number) => {
  const d = Math.floor((Date.now() - ms) / 86_400_000);
  return !ms ? '' : d < 1 ? 'hoy' : d === 1 ? 'ayer' : d < 60 ? `hace ${d} días` : d < 730 ? `hace ${Math.round(d / 30)} meses` : `hace ${Math.round(d / 365)} años`;
};

function Limpieza(props: { raiz: string; proyecto: Proyecto | null; cerrar: () => void }) {
  const [filas, setFilas] = createStore<Fila[]>([]);
  const [avance, setAvance] = createSignal<AvanceProyectos | null>(null);
  const [buscado, setBuscado] = createSignal(false);
  const [error, setError] = createSignal('');
  const [enviando, setEnviando] = createSignal(false);

  const cargar = (ps: Proyecto[]) => {
    setFilas(ps.map((p) => ({ p, marcadas: new Set(p.limpiables.filter((l) => l.recomendado).map((l) => l.ruta)) })));
    setBuscado(true);
  };
  const buscar = async () => {
    setError('');
    setAvance({ carpetas: 0, proyectos: 0 });
    try {
      cargar(await api.buscarProyectos(props.raiz, setAvance));
    } catch (e) {
      if (!String(e).includes('cancelada')) setError(String(e));
    } finally {
      setAvance(null);
    }
  };
  if (props.proyecto) cargar([props.proyecto]);
  else void buscar();

  const marcadas = createMemo(() => filas.flatMap((f) => f.p.limpiables.filter((l) => f.marcadas.has(l.ruta))));
  const recuperable = createMemo(() => marcadas().reduce((s, l) => s + l.tamano, 0));

  const alternar = (i: number, ruta: string, si: boolean) =>
    setFilas(i, produce((f) => {
      const s = new Set(f.marcadas);
      if (si) s.add(ruta);
      else s.delete(ruta);
      f.marcadas = s;
    }));

  const limpiar = async () => {
    setEnviando(true);
    try {
      await api.limpiarProyectos(marcadas().map((l) => l.ruta));
      aviso(`Enviando ${fmtTam(recuperable())} a la papelera · Ctrl+Z para deshacer`);
      props.cerrar();
    } catch (e) {
      setError(String(e));
    } finally {
      setEnviando(false);
    }
  };

  return (
    <Dialogo
      titulo="Limpiar proyectos"
      ancho={860}
      alCerrar={() => (avance() && void api.cancelarProyectos(), props.cerrar())}
      pie={
        <Show when={buscado() && filas.length}>
          <span class="pie-info">
            {marcadas().length} carpeta{marcadas().length === 1 ? '' : 's'} · se recuperan <b>{fmtTam(recuperable())}</b>
          </span>
          <button class="sec" onClick={props.cerrar}>Cancelar</button>
          <button class="peligro-b" disabled={!marcadas().length || enviando()} onClick={() => void limpiar()}>
            Enviar a la papelera
          </button>
        </Show>
      }
    >
      <div class="fila-campos">
        <span class="ruta-txt" title={props.raiz}>📁 {props.proyecto ? props.proyecto.ruta : props.raiz}</span>
        <Show when={props.proyecto}>
          <button class="sec" disabled={!!avance()} onClick={() => void buscar()}>Buscar en toda la carpeta</button>
        </Show>
      </div>
      <p class="nota">
        Solo se proponen carpetas que la herramienta de cada proyecto vuelve a generar (dependencias, compilaciones y cachés). Van a la
        papelera y se pueden recuperar con Ctrl+Z.
      </p>
      <Show when={avance()}>
        {(a) => (
          <div class="progreso-caja">
            <div class="giro" />
            <div>
              <b>Buscando proyectos…</b>
              <small> {a().carpetas.toLocaleString('es')} carpetas revisadas · {a().proyectos} proyectos</small>
            </div>
            <button class="sec" onClick={() => void api.cancelarProyectos()}>Cancelar</button>
          </div>
        )}
      </Show>
      <Show when={error()}>
        <div class="aviso-error">{error()}</div>
      </Show>
      <Show when={buscado() && !avance()}>
        <Show when={filas.length} fallback={<div class="vacio-p">No hay nada que limpiar aquí 🎉</div>}>
          <div class="grupos-dup">
            <For each={filas}>
              {(f, i) => (
                <div class="grupo-dup">
                  <div class="grupo-dup-cab">
                    <b>{f.p.nombre}</b>
                    <span class="tipos-proy">{f.p.tipos.map((t) => NOMBRE_TIPO[t]).join(' · ')}</span>
                    <span title={fmtFecha(f.p.modificado)}>{hace(f.p.modificado)}</span>
                  </div>
                  <For each={f.p.limpiables}>
                    {(l) => (
                      <div class="copia" classList={{ borrar: f.marcadas.has(l.ruta) }}>
                        <label class="casilla-l">
                          <input type="checkbox" checked={f.marcadas.has(l.ruta)} onChange={(e) => alternar(i(), l.ruta, e.currentTarget.checked)} />
                        </label>
                        <span class="copia-ruta" title={l.ruta}>
                          {l.nombre} <Show when={!l.recomendado}><small>entorno virtual: recrearlo lleva más tiempo</small></Show>
                        </span>
                        <span class="copia-fecha">{fmtTam(l.tamano)}</span>
                      </div>
                    )}
                  </For>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Show>
    </Dialogo>
  );
}

export function abrirLimpieza(raiz: string, proyecto: Proyecto | null = null): void {
  if (virtual(raiz)) return;
  abrirModal((cerrar) => <Limpieza raiz={raiz} proyecto={proyecto} cerrar={cerrar} />);
}
