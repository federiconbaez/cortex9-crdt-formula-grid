# cortex9-crdt-formula-grid

Una planilla **local-first** en Rust. Cada réplica escribe sin conexión, y cuando las réplicas intercambian operaciones **convergen al mismo contenido y a los mismos valores calculados**. Eso se cumple también cuando la fusión crea un ciclo de referencias que ninguna réplica escribió por sí sola.

## Por qué es distinto

Los CRDT de planilla habituales (LWW por celda) aseguran que el *texto* de cada celda converja. Lo que no aseguran es que la *hoja evaluada* tenga sentido.

Un ejemplo: la réplica 1 escribe `A1 = B1 + 1` y la réplica 2, sin haberlo visto, escribe `B1 = A1 + 1`. Cada escritura es válida por separado, pero la fusión forma un ciclo. Si cada réplica lo rompe según el orden en que le llegaron las operaciones, las hojas divergen.

En este repo el CRDT fusiona el **grafo de dependencias**, y la materialización es una función pura del estado:

1. Se arma el grafo fórmula → fórmula.
2. Se buscan las componentes fuertemente conexas cíclicas (Tarjan iterativo, sin recursión).
3. En cada una se pone en **cuarentena** la celda cuya escritura vigente tiene la marca de Lamport mayor: *la escritura más nueva pierde*. Se repite hasta que el grafo queda acíclico.
4. Se evalúa en orden topológico (Kahn). La celda en cuarentena conserva su fórmula y vale `Err(Cycle)`; las que dependen de ella valen `Err(Ref)`.

Como la cuarentena depende solo del conjunto de operaciones, todas las réplicas rompen el mismo ciclo en el mismo lugar, sin coordinarse.

## Arquitectura (hexagonal)

```
           ┌──────────────────── app ─────────────────────┐
           │  Replica<T: Transport, S: OpStore>  ·  sim    │
           └───────▲──────────────────────────▲────────────┘
                   │ puertos                  │
      ┌────────────┴───────┐        ┌─────────┴────────┐
      │ Transport          │        │ OpStore          │
      │  send / poll       │        │  append / load   │
      └──▲──────────▲──────┘        └────────▲─────────┘
         │          │                        │
     MemNet     TcpTransport             FileStore (JSONL)
   (simulada)  (JSON por línea)
                   ┌───────────── domain (puro) ─────────────┐
                   │ CellId · Formula · GridState (LWW CRDT)  │
                   │ materialize: Tarjan → cuarentena → Kahn  │
                   └──────────────────────────────────────────┘
```

`scripts/check-hexagonal.sh` corre en CI y falla si `src/domain` importa I/O, puertos o adaptadores.

## Uso

```bash
make test   # dominio + propiedades (proptest, 400 casos) + adaptadores (TCP, disco)
make demo   # 3 réplicas, 10 000 operaciones, red que reordena y duplica, semilla 42
make lint   # fmt + regla hexagonal + clippy -D warnings
```

Fórmulas soportadas: `+ - * /`, paréntesis, unario `-`, referencias (`B12`, hasta `ZZ9999`) y `SUM/MIN/MAX/AVG` con rangos (`SUM(A1:C3, D4)`).

## Resultados medidos (`make demo`, semilla 42)

| métrica | valor |
|---|---|
| operaciones | 10 000 sobre una región de 8×8 (para forzar choques) |
| entregas de red | 23 020, de las cuales 3 020 son duplicadas |
| ciclos creados por una escritura local | 23 |
| ciclos que aparecieron **al fusionar** | 47 |
| cuarentenas en la hoja final | 4 |
| convergencia de estado y hoja (3 réplicas) | OK, huella `c995e2968fbb81f0` |
| reconstrucción desde disco | OK |

## Límites

- Es LWW por celda: dos escrituras concurrentes sobre la misma celda no se fusionan carácter a carácter.
- Los rangos se limitan a 10 000 celdas y el anidamiento a 64 niveles, para que una fórmula hostil no pueda tumbar el proceso.
- `TcpTransport` conecta solo dos puntos y no tiene autenticación. Sirve para demostración y pruebas, no como protocolo de producción.
- La materialización recalcula toda la hoja; el recálculo incremental queda fuera del alcance.
