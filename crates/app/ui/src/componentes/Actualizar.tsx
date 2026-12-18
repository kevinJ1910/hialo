// Buscar e instalar actualizaciones sin salir de Hialo (ver actualizaciones.rs).
import { createSignal, For, Show } from 'solid-js';
import { api, nativo } from '../api';
import { estado, guardarAjustes } from '../estado';
import type { Actualizacion } from '../tipos';
import { aviso } from '../ui';
import { fmtTam } from '../util';
import { abrirModal, Dialogo } from './Dialogo';

/** Versión que el usuario decidió saltarse: al arrancar no se vuelve a ofrecer. */
const CLAVE_OMITIDA = 'hialo.actualizacionOmitida';

/** Notas de la versión (Markdown de GitHub) en bloques simples: títulos, viñetas y párrafos. */
function bloques(md: string): { tipo: 'titulo' | 'punto' | 'parrafo'; texto: string }[] {
  return md
    .replace(/\r/g, '')
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
    .map((l) => {
      const limpio = (s: string) => s.replace(/\*\*(.+?)\*\*/g, '$1').replace(/`([^`]+)`/g, '$1').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1');
      if (/^#{1,6}\s/.test(l)) return { tipo: 'titulo' as const, texto: limpio(l.replace(/^#+\s*/, '')) };
      if (/^[-*]\s/.test(l)) return { tipo: 'punto' as const, texto: limpio(l.replace(/^[-*]\s*/, '')) };
      return { tipo: 'parrafo' as const, texto: limpio(l) };
    });
}

/** Abre la página en el navegador del sistema (la ventana de Hialo no navega fuera de la app). */
function abrirPagina(e: MouseEvent, url: string): void {
  e.preventDefault();
  // La dirección viene de la red: solo se abren páginas de las versiones de Hialo.
  if (!url.startsWith('https://github.com/kevinJ1910/hialo/')) return;
  if (nativo) void api.abrir(url).catch((x) => aviso(String(x), true));
  else window.open(url, '_blank', 'noopener');
}

function Actualizar(props: { info: Actualizacion; cerrar: () => void }) {
  const [descargando, setDescargando] = createSignal(false);
  const [avance, setAvance] = createSignal({ hechos: 0, total: props.info.tamano });
  const [error, setError] = createSignal('');
  const pct = () => (avance().total ? Math.min(100, (avance().hechos / avance().total) * 100) : 0);
  const fecha = () => (props.info.fecha ? new Date(props.info.fecha).toLocaleDateString('es', { day: 'numeric', month: 'long', year: 'numeric' }) : '');

  const instalar = async () => {
    setError('');
    setDescargando(true);
    try {
      await api.instalarActualizacion((p) => setAvance(p));
      aviso('Instalando la actualización… Hialo se volverá a abrir al terminar');
    } catch (e) {
      setError(String(e));
      setDescargando(false);
    }
  };
  const omitir = () => {
    localStorage.setItem(CLAVE_OMITIDA, props.info.version);
    props.cerrar();
  };

  return (
    <Dialogo
      titulo="Hay una versión nueva de Hialo"
      ancho={560}
      alCerrar={() => !descargando() && props.cerrar()}
      pie={
        <Show
          when={!descargando()}
          fallback={<span class="pie-info">Descargando… no cierres Hialo</span>}
        >
          <button class="enlace act-omitir" onClick={omitir}>
            Omitir esta versión
          </button>
          <button class="act-sec" onClick={() => props.cerrar()}>
            Más tarde
          </button>
          <button onClick={() => void instalar()}>{nativo ? 'Actualizar ahora' : 'Actualizar (simulado)'}</button>
        </Show>
      }
    >
      <div class="act-cab">
        <img src="/icono.svg" alt="" class="act-logo" />
        <div>
          <div class="act-versiones">
            <span class="act-vieja">{props.info.actual}</span>
            <span class="act-flecha">→</span>
            <span class="act-nueva">{props.info.version}</span>
          </div>
          <small class="act-meta">
            {fecha()}
            {props.info.tamano ? ` · ${fmtTam(props.info.tamano)}` : ''} ·{' '}
            <a href={props.info.pagina} onClick={(e) => abrirPagina(e, props.info.pagina)}>
              Ver en GitHub
            </a>
          </small>
        </div>
      </div>
      <Show when={props.info.notas.trim()}>
        <div class="act-notas">
          <For each={bloques(props.info.notas)}>
            {(b) => (b.tipo === 'titulo' ? <h4>{b.texto}</h4> : b.tipo === 'punto' ? <p class="act-punto">{b.texto}</p> : <p>{b.texto}</p>)}
          </For>
        </div>
      </Show>
      <Show when={descargando()}>
        <div class="act-progreso">
          <div class="barra-act">
            <b style={{ width: `${pct()}%` }} />
          </div>
          <small>
            {fmtTam(avance().hechos)} de {fmtTam(avance().total)}
          </small>
        </div>
      </Show>
      <Show when={error()}>
        <p class="act-error">{error()}</p>
      </Show>
      <p class="act-nota">Se descarga el instalador oficial de GitHub, se comprueba su huella SHA-256 y se instala sin preguntas. Tus ajustes y archivos no se tocan.</p>
    </Dialogo>
  );
}

let buscando = false;

/** Busca una versión nueva. `silencioso`: al arrancar, sin avisos si no hay nada o si falla. */
export async function buscarActualizaciones(silencioso = false): Promise<void> {
  if (buscando) return;
  buscando = true;
  try {
    const info = await api.buscarActualizacion();
    refrescarVersion(info);
    if (!info.disponible) {
      if (!silencioso) aviso(`Hialo está al día (versión ${info.actual})`);
      return;
    }
    if (silencioso && localStorage.getItem(CLAVE_OMITIDA) === info.version) return;
    abrirModal((cerrar) => <Actualizar info={info} cerrar={cerrar} />);
  } catch (e) {
    if (!silencioso) aviso(String(e), true);
  } finally {
    buscando = false;
  }
}

/** Texto de la versión en Ajustes › Actualizaciones. */
function refrescarVersion(info?: Actualizacion): void {
  const el = document.querySelector('#s-version');
  if (!el) return;
  el.textContent = info ? (info.disponible ? `Versión ${info.actual} · hay una nueva: ${info.version}` : `Versión ${info.actual} · al día`) : `Versión ${__VERSION__}`;
}

/** Ajustes › Actualizaciones y comprobación al arrancar (si está activada). */
export function iniciarActualizaciones(): void {
  refrescarVersion();
  const auto = document.querySelector<HTMLInputElement>('#s-actualizar-auto');
  if (auto) {
    auto.checked = estado.ajustes.buscarActualizaciones;
    auto.onchange = () => {
      estado.ajustes.buscarActualizaciones = auto.checked;
      guardarAjustes();
    };
  }
  const b = document.querySelector<HTMLButtonElement>('#s-actualizar');
  if (b) b.onclick = () => void buscarActualizaciones(false);
  // Un rato después de arrancar, para no competir con la primera carpeta.
  if (estado.ajustes.buscarActualizaciones) setTimeout(() => void buscarActualizaciones(true), 6000);
}
