// Lateral de organización (colecciones, etiquetas y espacios de trabajo) y el selector de etiquetas.
import { createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { api } from '../api';
import { abrirDisposicion, serializar } from '../disposicion';
import { bus } from '../estado';
import { COLORES, org, refrescarEspacios, refrescarMarcas, rutaMarca } from '../org';
import type { ClaseMarca, Marca } from '../tipos';
import { aviso, menu, pedirTexto } from '../ui';

const [marcas, setMarcas] = createSignal<Marca[]>([]);
const [espacios, setEspacios] = createSignal(org.espacios);

const colorLibre = (): string => COLORES[org.marcas.size % COLORES.length];
const error = (e: unknown) => aviso(String(e), true);

export async function crearMarca(clase: ClaseMarca): Promise<number | null> {
  const nombre = await pedirTexto(clase === 'coleccion' ? 'Nombre de la colección' : 'Nombre de la etiqueta', '');
  if (!nombre) return null;
  try {
    const id = await api.crearMarca(nombre, colorLibre(), clase);
    await refrescarMarcas();
    return id;
  } catch (e) {
    error(e);
    return null;
  }
}

function menuMarca(e: MouseEvent, m: Marca): void {
  e.preventDefault();
  e.stopPropagation();
  menu(e.clientX, e.clientY, [
    {
      texto: 'Renombrar…',
      icono: '✎',
      accion: async () => {
        const n = await pedirTexto('Nuevo nombre', m.nombre);
        if (n) await api.editarMarca(m.id, n, m.color).then(refrescarMarcas, error);
      },
    },
    '-',
    ...COLORES.map((c) => ({
      texto: c === m.color ? 'Color actual' : 'Usar este color',
      icono: `<i class="punto" style="background:${c}"></i>`,
      accion: () => void api.editarMarca(m.id, m.nombre, c).then(refrescarMarcas, error),
    })),
    '-',
    {
      texto: m.clase === 'coleccion' ? 'Borrar colección (los archivos no se tocan)' : 'Borrar etiqueta (los archivos no se tocan)',
      icono: '🗑',
      peligro: true,
      accion: () => void api.borrarMarca(m.id).then(refrescarMarcas, error),
    },
  ]);
}

async function guardarEspacio(nombre?: string): Promise<void> {
  const n = nombre ?? (await pedirTexto('Nombre del espacio de trabajo', ''));
  if (!n) return;
  try {
    await api.guardarEspacio(n, serializar());
    await refrescarEspacios();
    aviso(`Espacio «${n}» guardado`);
  } catch (e) {
    error(e);
  }
}

export function abrirEspacio(nombre: string): void {
  const e = org.espacios.find((x) => x.nombre === nombre);
  if (e) void abrirDisposicion(e.datos).then((ok) => ok || aviso('No se pudo abrir el espacio de trabajo', true));
}

function Seccion(props: { titulo: string; clase: ClaseMarca }) {
  const lista = () => marcas().filter((m) => m.clase === props.clase);
  return (
    <section>
      <h6 class="h-con-boton">
        {props.titulo}
        <button class="mini-boton" title={props.clase === 'coleccion' ? 'Nueva colección' : 'Nueva etiqueta'} onClick={() => void crearMarca(props.clase)}>
          ＋
        </button>
      </h6>
      <nav>
        <For each={lista()} fallback={<div class="pista">{props.clase === 'coleccion' ? 'Agrupa archivos de cualquier carpeta sin moverlos' : 'Clic derecho en un archivo › Etiquetar'}</div>}>
          {(m) => (
            <div class="item-lateral" data-r={rutaMarca(m.id)} title={`${m.nombre} · ${m.cuenta} elementos`} on:contextmenu={(e) => menuMarca(e, m)}>
              <span class="ic">{m.clase === 'coleccion' ? <span style={{ color: m.color }}>◆</span> : <i class="punto" style={{ background: m.color }} />}</span>
              <span class="t">{m.nombre}</span>
              <small class="cuenta">{m.cuenta}</small>
            </div>
          )}
        </For>
      </nav>
    </section>
  );
}

function Lateral() {
  return (
    <>
      <Seccion titulo="Colecciones" clase="coleccion" />
      <Seccion titulo="Etiquetas" clase="etiqueta" />
      <section>
        <h6 class="h-con-boton">
          Espacios de trabajo
          <button class="mini-boton" title="Guardar las pestañas y paneles actuales" onClick={() => void guardarEspacio()}>
            ＋
          </button>
        </h6>
        <nav>
          <For each={espacios()} fallback={<div class="pista">Guarda tus pestañas y paneles para volver con un clic</div>}>
            {(e) => (
              <div
                class="item-lateral"
                title="Abrir este espacio de trabajo"
                on:click={(ev) => (ev.stopPropagation(), abrirEspacio(e.nombre))}
                on:contextmenu={(ev) => {
                  ev.preventDefault();
                  ev.stopPropagation();
                  menu(ev.clientX, ev.clientY, [
                    { texto: 'Abrir', icono: '↗', accion: () => abrirEspacio(e.nombre) },
                    { texto: 'Actualizar con lo que hay abierto', icono: '⟳', accion: () => void guardarEspacio(e.nombre) },
                    '-',
                    { texto: 'Borrar', icono: '🗑', peligro: true, accion: () => void api.borrarEspacio(e.nombre).then(refrescarEspacios, error) },
                  ]);
                }}
              >
                <span class="ic">🗂</span>
                <span class="t">{e.nombre}</span>
              </div>
            )}
          </For>
        </nav>
      </section>
    </>
  );
}

export function iniciarOrganizar(destino: HTMLElement): void {
  bus.on('marcas', () => setMarcas([...org.marcas.values()]));
  bus.on('espacios', () => setEspacios([...org.espacios]));
  render(() => <Lateral />, destino);
  void refrescarMarcas();
  void refrescarEspacios();
}

export { guardarEspacio };

// ------------------------------------------------------------ selector de etiquetas

/**
 * Selector para poner o quitar etiquetas y colecciones a `rutas`. `actuales` dice qué marcas tiene
 * ya cada ruta (para mostrar casillas marcadas, a medias o vacías).
 */
export function abrirEtiquetar(x: number, y: number, rutas: string[], actuales: Map<string, number[]>): void {
  const cont = document.createElement('div');
  document.body.append(cont);
  const cuenta = (id: number) => rutas.filter((r) => actuales.get(r)?.includes(id)).length;
  const [estadoMarcas, setEstado] = createSignal(new Map([...org.marcas.keys()].map((id) => [id, cuenta(id)])));
  let desmontar = () => {};
  const cerrar = () => {
    desmontar();
    cont.remove();
  };

  const alternar = async (m: Marca) => {
    const todas = estadoMarcas().get(m.id) === rutas.length;
    try {
      await api.marcar(rutas, m.id, !todas);
      for (const r of rutas) {
        const v = (actuales.get(r) ?? []).filter((i) => i !== m.id);
        actuales.set(r, todas ? v : [...v, m.id]);
      }
      setEstado(new Map(estadoMarcas()).set(m.id, todas ? 0 : rutas.length));
      await refrescarMarcas();
    } catch (e) {
      error(e);
    }
  };

  function Selector() {
    let caja!: HTMLDivElement, entrada!: HTMLInputElement;
    const fuera = (e: PointerEvent) => !caja.contains(e.target as Node) && cerrar();
    const tecla = (e: KeyboardEvent) => e.key === 'Escape' && (e.preventDefault(), e.stopPropagation(), cerrar());
    onMount(() => {
      setTimeout(() => window.addEventListener('pointerdown', fuera, true));
      window.addEventListener('keydown', tecla, true);
      const r = caja.getBoundingClientRect();
      caja.style.left = `${Math.min(x, innerWidth - r.width - 8)}px`;
      caja.style.top = `${Math.min(y, innerHeight - r.height - 8)}px`;
      entrada.focus();
    });
    onCleanup(() => {
      window.removeEventListener('pointerdown', fuera, true);
      window.removeEventListener('keydown', tecla, true);
    });
    const crear = async (e: Event) => {
      e.preventDefault();
      const nombre = entrada.value.trim();
      if (!nombre) return;
      try {
        const id = await api.crearMarca(nombre, colorLibre(), 'etiqueta');
        await api.marcar(rutas, id, true);
        for (const r of rutas) actuales.set(r, [...(actuales.get(r) ?? []), id]);
        await refrescarMarcas();
        setEstado(new Map(estadoMarcas()).set(id, rutas.length));
        entrada.value = '';
      } catch (x) {
        error(x);
      }
    };
    const grupo = (clase: ClaseMarca) => marcas().filter((m) => m.clase === clase);
    const Fila = (p: { m: Marca }) => {
      const n = () => estadoMarcas().get(p.m.id) ?? 0;
      return (
        <button class="etq-fila" classList={{ todas: n() === rutas.length, algunas: n() > 0 && n() < rutas.length }} onClick={() => void alternar(p.m)}>
          <span class="casilla" />
          <i class="punto" style={{ background: p.m.color }} />
          <span>{p.m.nombre}</span>
        </button>
      );
    };
    return (
      <div class="etiquetar" ref={caja}>
        <div class="etq-titulo">{rutas.length === 1 ? 'Etiquetas y colecciones' : `${rutas.length} elementos`}</div>
        <Show when={grupo('etiqueta').length}>
          <div class="etq-grupo">Etiquetas</div>
          <For each={grupo('etiqueta')}>{(m) => <Fila m={m} />}</For>
        </Show>
        <Show when={grupo('coleccion').length}>
          <div class="etq-grupo">Colecciones</div>
          <For each={grupo('coleccion')}>{(m) => <Fila m={m} />}</For>
        </Show>
        <form onSubmit={(e) => void crear(e)}>
          <input ref={entrada} placeholder="Nueva etiqueta y Intro" spellcheck={false} maxLength={60} onKeyDown={(e) => e.stopPropagation()} />
        </form>
      </div>
    );
  }
  desmontar = render(() => <Selector />, cont);
}
