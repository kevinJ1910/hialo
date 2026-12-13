// Ventana modal reutilizable para las herramientas (reglas, duplicados, renombrado…).
// Mientras hay una abierta, los atajos de la lista no se aplican (ver `modalAbierto` en main.ts).
import { createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { render } from 'solid-js/web';

export function Dialogo(props: {
  titulo: string;
  ancho?: number;
  alCerrar: () => void;
  /** Devuelve true si el diálogo usó la tecla Esc para otra cosa (p. ej. cancelar una captura). */
  alEscape?: () => boolean;
  pie?: JSX.Element;
  children: JSX.Element;
}) {
  let hoja!: HTMLElement;
  const tecla = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      if (props.alEscape?.()) return e.preventDefault();
      e.preventDefault();
      props.alCerrar();
    }
  };
  onMount(() => {
    window.addEventListener('keydown', tecla, true);
    // Primero un campo de texto (p. ej. la contraseña); si no hay, el primer botón.
    (hoja.querySelector<HTMLElement>('input:not([type=checkbox]):not([type=radio]), textarea') ?? hoja.querySelector<HTMLElement>('select, button'))?.focus();
  });
  onCleanup(() => window.removeEventListener('keydown', tecla, true));
  return (
    <div class="modal" onPointerDown={(e) => e.target === e.currentTarget && props.alCerrar()}>
      <section class="modal-hoja" ref={hoja} style={{ width: `min(${props.ancho ?? 760}px, 94vw)` }}>
        <header class="modal-cab">
          <h3>{props.titulo}</h3>
          <button class="icono" title="Cerrar (Esc)" onClick={() => props.alCerrar()}>
            ✕
          </button>
        </header>
        <div class="modal-cuerpo">{props.children}</div>
        {props.pie && <footer class="modal-pie">{props.pie}</footer>}
      </section>
    </div>
  );
}

/** Monta un componente modal en el documento y devuelve cómo cerrarlo. */
export function abrirModal(crear: (cerrar: () => void) => JSX.Element): () => void {
  const cont = document.createElement('div');
  document.body.append(cont);
  let desmontar = () => {};
  const cerrar = () => {
    desmontar();
    cont.remove();
  };
  desmontar = render(() => crear(cerrar), cont);
  return cerrar;
}

export const modalAbierto = (): boolean => !!document.querySelector('.modal');

/** Botón peligroso que pide un segundo clic antes de actuar (para lo que no se puede deshacer). */
export function BotonConfirmar(props: { texto: string; accion: () => void; deshabilitado?: boolean }) {
  const [armado, setArmado] = createSignal(false);
  let t = 0;
  onCleanup(() => clearTimeout(t));
  return (
    <button
      class="peligro-b"
      disabled={props.deshabilitado}
      onClick={() => {
        if (armado()) {
          setArmado(false);
          props.accion();
        } else {
          setArmado(true);
          t = window.setTimeout(() => setArmado(false), 4000);
        }
      }}
    >
      {armado() ? '¿Seguro? No se puede deshacer · pulsa otra vez' : props.texto}
    </button>
  );
}
