// Bóveda cifrada: crear, desbloquear, agregar, extraer y papelera. Todo el cifrado ocurre en Rust;
// aquí solo viajan la contraseña (al abrir o crear) y los nombres ya descifrados.
import { createMemo, createSignal, For, Show } from 'solid-js';
import { api, escuchar } from '../api';
import { bus, estado } from '../estado';
import type { Avance, ContenidoBoveda } from '../tipos';
import { aviso } from '../ui';
import { fmtFecha, fmtTam, nombreDe, padreDe } from '../util';
import { abrirModal, BotonConfirmar, Dialogo } from './Dialogo';

/** Puntuación orientativa de 0 a 4 (longitud y variedad); no sustituye a una frase larga. */
function fuerza(c: string): number {
  if (c.length < 8) return 0;
  const clases = [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z\d]/].filter((r) => r.test(c)).length;
  return Math.min(4, (c.length >= 12 ? 2 : 1) + (clases >= 3 ? 1 : 0) + (c.length >= 16 ? 1 : 0));
}
const FUERZA = ['Demasiado corta', 'Débil', 'Aceptable', 'Buena', 'Muy buena'];

function Crear(props: { carpeta: string; rutas?: string[]; cerrar: () => void }) {
  const [nombre, setNombre] = createSignal('Privado');
  const [c1, setC1] = createSignal('');
  const [c2, setC2] = createSignal('');
  const [entiendo, setEntiendo] = createSignal(false);
  const [error, setError] = createSignal('');
  const [creando, setCreando] = createSignal(false);
  const valido = () => nombre().trim() && c1().length >= 8 && c1() === c2() && entiendo();
  const crear = async (e: Event) => {
    e.preventDefault();
    if (!valido()) return;
    setCreando(true);
    try {
      const ruta = await api.crearBoveda(props.carpeta, nombre().trim(), c1());
      setC1('');
      setC2('');
      bus.emit('cambios', [props.carpeta]);
      props.cerrar();
      abrirBoveda(ruta, props.rutas);
    } catch (x) {
      setError(String(x));
    } finally {
      setCreando(false);
    }
  };
  return (
    <Dialogo titulo="Nueva bóveda cifrada" ancho={520} alCerrar={props.cerrar}>
      <form class="form-boveda" onSubmit={(e) => void crear(e)}>
        <label>Nombre<input value={nombre()} onInput={(e) => setNombre(e.currentTarget.value)} /></label>
        <label>Contraseña<input type="password" autocomplete="new-password" value={c1()} onInput={(e) => setC1(e.currentTarget.value)} /></label>
        <div class="fuerza" data-n={fuerza(c1())}><i /><span>{FUERZA[fuerza(c1())]}</span></div>
        <label>Repite la contraseña<input type="password" autocomplete="new-password" value={c2()} onInput={(e) => setC2(e.currentTarget.value)} /></label>
        <Show when={c2() && c1() !== c2()}><small class="error-txt">No coinciden</small></Show>
        <p class="nota">
          Los archivos se cifran con XChaCha20-Poly1305 y la contraseña se protege con Argon2id. Hialo no guarda la contraseña en ningún sitio.
        </p>
        <label class="casilla-l aviso-fuerte">
          <input type="checkbox" checked={entiendo()} onChange={(e) => setEntiendo(e.currentTarget.checked)} />
          Entiendo que si olvido la contraseña no hay forma de recuperar el contenido.
        </label>
        <Show when={error()}><div class="aviso-error">{error()}</div></Show>
        <div class="modal-pie">
          <button type="button" class="sec" onClick={props.cerrar}>Cancelar</button>
          <button type="submit" disabled={!valido() || creando()}>{creando() ? 'Creando…' : 'Crear bóveda'}</button>
        </div>
      </form>
    </Dialogo>
  );
}

export function crearBoveda(carpeta: string, rutas?: string[]): void {
  if (carpeta.startsWith('marca:')) return;
  abrirModal((cerrar) => <Crear carpeta={carpeta} rutas={rutas} cerrar={cerrar} />);
}

/** Bóvedas usadas en este equipo (para ofrecerlas en el menú «Cifrar en…»). */
export function bovedasConocidas(): string[] {
  try {
    return JSON.parse(localStorage.getItem('bovedas') ?? '[]') as string[];
  } catch {
    return [];
  }
}
function recordar(ruta: string): void {
  localStorage.setItem('bovedas', JSON.stringify([ruta, ...bovedasConocidas().filter((r) => r !== ruta)].slice(0, 6)));
}

function Vista(props: { ruta: string; rutas?: string[]; cerrar: () => void }) {
  recordar(props.ruta);
  const [contenido, setContenido] = createSignal<ContenidoBoveda | null>(null);
  const [contrasena, setContrasena] = createSignal('');
  const [abriendo, setAbriendo] = createSignal(false);
  const [error, setError] = createSignal('');
  const [sel, setSel] = createSignal<Set<string>>(new Set());
  const [verPapelera, setVerPapelera] = createSignal(false);
  const [avance, setAvance] = createSignal<Avance | null>(null);
  const [quitarOriginales, setQuitarOriginales] = createSignal(false);
  const [filtro, setFiltro] = createSignal('');
  const [pendientes, setPendientes] = createSignal<string[]>(props.rutas ?? []);

  void api.bovedaAbierta(props.ruta).then((abierta) => {
    if (abierta) void api.contenidoBoveda(props.ruta).then(setContenido);
  });
  escuchar('boveda-cerrada', (r) => r === props.ruta && (setContenido(null), aviso('La bóveda se cerró por inactividad')));

  const desbloquear = async (e: Event) => {
    e.preventDefault();
    setAbriendo(true);
    setError('');
    try {
      setContenido(await api.abrirBoveda(props.ruta, contrasena()));
    } catch (x) {
      setError(String(x));
    } finally {
      setContrasena('');
      setAbriendo(false);
    }
  };
  const lista = createMemo(() => {
    const c = contenido();
    const f = filtro().toLowerCase();
    return (verPapelera() ? c?.papelera : c?.elementos)?.filter((e) => !f || e.ruta.toLowerCase().includes(f)).sort((a, b) => a.ruta.localeCompare(b.ruta)) ?? [];
  });
  const total = createMemo(() => contenido()?.elementos.reduce((s, e) => s + e.tamano, 0) ?? 0);
  const ids = () => [...sel()];
  const operar = async (f: () => Promise<ContenidoBoveda>, ok: string) => {
    setError('');
    try {
      setContenido(await f());
      setSel(new Set<string>());
      aviso(ok);
    } catch (x) {
      setError(String(x));
    }
  };
  const agregar = async () => {
    const rutas = pendientes();
    if (!rutas.length) return setError('Cierra esta ventana, selecciona archivos o carpetas y usa clic derecho › «Cifrar en la bóveda…».');
    setAvance({ hechos: 0, total: rutas.length, actual: '' });
    await operar(() => api.agregarABoveda(props.ruta, rutas, quitarOriginales(), setAvance), quitarOriginales() ? 'Cifrado. Los originales van a la papelera (Ctrl+Z para deshacer)' : 'Cifrado y agregado a la bóveda');
    if (!error()) setPendientes([]);
    setAvance(null);
  };
  const extraer = async () => {
    const destino = estado.activo && !estado.activo.ruta.startsWith('marca:') ? estado.activo.ruta : padreDe(props.ruta);
    try {
      const r = await api.extraerDeBoveda(props.ruta, ids(), destino);
      aviso(`${r.length} archivo${r.length === 1 ? '' : 's'} descifrado${r.length === 1 ? '' : 's'} en ${nombreDe(destino)}`);
      bus.emit('cambios', [destino]);
      setSel(new Set<string>());
    } catch (x) {
      setError(String(x));
    }
  };
  const cerrarBoveda = () => {
    void api.cerrarBoveda(props.ruta);
    props.cerrar();
  };
  const alternar = (id: string, si: boolean) => {
    const s = new Set(sel());
    if (si) s.add(id);
    else s.delete(id);
    setSel(s);
  };

  return (
    <Dialogo
      titulo={`🔒 ${nombreDe(props.ruta).replace(/\.boveda$/, '')}`}
      ancho={900}
      alCerrar={props.cerrar}
      pie={
        <Show when={contenido()}>
          <span class="pie-info">{contenido()!.elementos.length} {contenido()!.elementos.length === 1 ? 'archivo' : 'archivos'} · {fmtTam(total())}</span>
          <button class="sec" onClick={() => cambiarContrasena(props.ruta)}>Cambiar contraseña</button>
          <button class="sec" onClick={cerrarBoveda}>Bloquear</button>
        </Show>
      }
    >
      <Show
        when={contenido()}
        fallback={
          <form class="form-boveda" onSubmit={(e) => void desbloquear(e)}>
            <p class="nota">Esta carpeta es una bóveda cifrada. Escribe la contraseña para ver su contenido.</p>
            <input type="password" placeholder="Contraseña" autocomplete="current-password" value={contrasena()} onInput={(e) => setContrasena(e.currentTarget.value)} />
            <Show when={error()}><div class="aviso-error">{error()}</div></Show>
            <div class="modal-pie">
              <button type="submit" disabled={!contrasena() || abriendo()}>{abriendo() ? 'Comprobando…' : 'Desbloquear'}</button>
            </div>
          </form>
        }
      >
        <div class="fila-campos">
          <div class="seg">
            <button classList={{ on: !verPapelera() }} onClick={() => (setVerPapelera(false), setSel(new Set<string>()))}>Archivos</button>
            <button classList={{ on: verPapelera() }} onClick={() => (setVerPapelera(true), setSel(new Set<string>()))}>Papelera ({contenido()!.papelera.length})</button>
          </div>
          <input class="filtro-b" placeholder="Filtrar…" value={filtro()} onInput={(e) => setFiltro(e.currentTarget.value)} />
          <span class="flex" />
          <Show
            when={!verPapelera()}
            fallback={
              <>
                <button class="sec" disabled={!sel().size} onClick={() => void operar(() => api.recuperarEnBoveda(props.ruta, ids()), 'Recuperado')}>Recuperar</button>
                <BotonConfirmar texto="Vaciar papelera" deshabilitado={!contenido()!.papelera.length} accion={() => void operar(() => api.vaciarPapeleraBoveda(props.ruta), 'Papelera vaciada')} />
              </>
            }
          >
            <button class="sec" disabled={!sel().size} onClick={() => void extraer()} title="Descifra una copia en la carpeta del panel activo">Extraer aquí</button>
            <button class="sec" disabled={!sel().size} onClick={() => void operar(() => api.quitarDeBoveda(props.ruta, ids()), 'Movido a la papelera de la bóveda')}>Quitar</button>
            <Show when={pendientes().length}>
              <button disabled={!!avance()} onClick={() => void agregar()}>Cifrar {pendientes().length} elemento{pendientes().length === 1 ? '' : 's'}</button>
            </Show>
          </Show>
        </div>
        <Show when={!verPapelera() && pendientes().length}>
          <p class="nota">Para cifrar: <b>{pendientes().map(nombreDe).slice(0, 4).join(', ')}{pendientes().length > 4 ? '…' : ''}</b></p>
          <label class="casilla-l nota">
            <input type="checkbox" checked={quitarOriginales()} onChange={(e) => setQuitarOriginales(e.currentTarget.checked)} />
            Después de cifrar, enviar los originales a la papelera y borrar sus versiones del historial (solo si todo se cifró y verificó). Vacía la papelera del sistema para que no quede ninguna copia sin cifrar.
          </label>
        </Show>
        <Show when={avance()}>
          {(a) => (
            <div class="progreso-caja">
              <div class="giro" />
              <div>
                <b>Cifrando…</b> <small>{a().hechos} de {a().total} · {a().actual}</small>
              </div>
            </div>
          )}
        </Show>
        <Show when={error()}><div class="aviso-error">{error()}</div></Show>
        <Show when={lista().length} fallback={<div class="vacio-p">{verPapelera() ? 'La papelera de la bóveda está vacía.' : 'La bóveda está vacía. Selecciona archivos y usa clic derecho › «Cifrar en la bóveda…».'}</div>}>
          <div class="grupos-dup">
            <div class="grupo-dup">
              <For each={lista()}>
                {(e) => (
                  <div class="copia" classList={{ borrar: sel().has(e.id) }}>
                    <label class="casilla-l"><input type="checkbox" checked={sel().has(e.id)} onChange={(x) => alternar(e.id, x.currentTarget.checked)} /></label>
                    <span class="copia-ruta" title={e.ruta}>{nombreDe(e.ruta)} <small>{e.ruta.includes('/') ? e.ruta.slice(0, e.ruta.lastIndexOf('/')) : ''}</small></span>
                    <span class="copia-fecha">{fmtTam(e.tamano)}</span>
                    <span class="copia-fecha">{fmtFecha(e.eliminado ?? e.modificado)}</span>
                  </div>
                )}
              </For>
            </div>
          </div>
        </Show>
      </Show>
    </Dialogo>
  );
}

export function abrirBoveda(ruta: string, rutas?: string[]): void {
  abrirModal((cerrar) => <Vista ruta={ruta} rutas={rutas} cerrar={cerrar} />);
}

function CambiarContrasena(props: { ruta: string; cerrar: () => void }) {
  const [actual, setActual] = createSignal('');
  const [nueva, setNueva] = createSignal('');
  const [repetida, setRepetida] = createSignal('');
  const [error, setError] = createSignal('');
  const enviar = async (e: Event) => {
    e.preventDefault();
    try {
      await api.cambiarContrasenaBoveda(props.ruta, actual(), nueva());
      aviso('Contraseña cambiada');
      props.cerrar();
    } catch (x) {
      setError(String(x));
    } finally {
      setActual('');
    }
  };
  return (
    <Dialogo titulo="Cambiar la contraseña de la bóveda" ancho={480} alCerrar={props.cerrar}>
      <form class="form-boveda" onSubmit={(e) => void enviar(e)}>
        <label>Contraseña actual<input type="password" value={actual()} onInput={(e) => setActual(e.currentTarget.value)} /></label>
        <label>Nueva contraseña<input type="password" autocomplete="new-password" value={nueva()} onInput={(e) => setNueva(e.currentTarget.value)} /></label>
        <div class="fuerza" data-n={fuerza(nueva())}><i /><span>{FUERZA[fuerza(nueva())]}</span></div>
        <label>Repite la nueva<input type="password" autocomplete="new-password" value={repetida()} onInput={(e) => setRepetida(e.currentTarget.value)} /></label>
        <Show when={error()}><div class="aviso-error">{error()}</div></Show>
        <div class="modal-pie">
          <button type="button" class="sec" onClick={props.cerrar}>Cancelar</button>
          <button type="submit" disabled={!actual() || nueva().length < 8 || nueva() !== repetida()}>Cambiar</button>
        </div>
      </form>
    </Dialogo>
  );
}

function cambiarContrasena(ruta: string): void {
  abrirModal((cerrar) => <CambiarContrasena ruta={ruta} cerrar={cerrar} />);
}
