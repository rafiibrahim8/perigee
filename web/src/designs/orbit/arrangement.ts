/** Where clients appear around the server, in percent of the map. */

export interface Orbiter {
  id: number;
  name: string;
  /** Absent if there never was a handshake. */
  secondsSinceHandshake: number | undefined;
}

export interface Place {
  x: number;
  y: number;
  /** Several if there is no room for each of them. */
  ids: number[];
}

/** How much room names need. It differs between phones and large screens. */
export interface Scale {
  letter: number;
  longestName: number;
  height: number;
}

const CENTER = 50;
/** Seconds since the last handshake, and how far away that is. The rings are at these distances. */
const DISTANCES = [
  [10, 14],
  [60, 18],
  [600, 28],
  [86_400, 38],
  [4_000_000, 45],
] as const;
const FARTHEST = 45;
/** Spreads any number of neighbours evenly. */
const GOLDEN_ANGLE = 137.508;
const TRIES = 24;
const SERVER_SIZE = 15;
const MARGIN = 1;

/** The names of the rings, which are above the server. */
export interface RingName {
  y: number;
  name: string;
}

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

export function distanceOf(seconds: number | undefined): number {
  if (seconds === undefined) return FARTHEST;
  let [nearSeconds, near]: readonly [number, number] = DISTANCES[0];
  for (const [farSeconds, far] of DISTANCES) {
    if (seconds <= farSeconds) {
      if (farSeconds === nearSeconds) return far;
      const elapsed = Math.log(Math.max(seconds, nearSeconds) / nearSeconds);
      return near + ((far - near) * elapsed) / Math.log(farSeconds / nearSeconds);
    }
    [nearSeconds, near] = [farSeconds, far];
  }
  return FARTHEST;
}

const overlap = (one: Box, other: Box) =>
  Math.abs(one.x - other.x) * 2 < one.width + other.width &&
  Math.abs(one.y - other.y) * 2 < one.height + other.height;

/** Tries both sides in turn, so a client stays close to where it belongs. */
function turn(attempt: number): number {
  const side = attempt % 2 === 0 ? 1 : -1;
  return side * Math.ceil(attempt / 2) * (360 / TRIES);
}

/** Keeps clients where they are for as long as there is room for them. */
export class Arrangement {
  #attempts = new Map<number, number>();

  arrange(orbiters: readonly Orbiter[], scale: Scale, rings: readonly RingName[] = []): Place[] {
    const taken: Box[] = [
      { x: CENTER, y: CENTER, width: SERVER_SIZE, height: SERVER_SIZE },
      ...rings.map(({ y, name }) => ({
        x: CENTER,
        y,
        width: name.length * scale.letter,
        height: scale.height / 3,
      })),
    ];
    const places: Place[] = [];
    const attempts = new Map<number, number>();
    for (const orbiter of orbiters) {
      const free = this.#findRoom(orbiter, scale, taken);
      if (free) {
        attempts.set(orbiter.id, free.attempt);
        taken.push(free.box);
        places.push({ ...free.position, ids: [orbiter.id] });
      } else {
        joinNearest(places, positionOf(orbiter, 0)).ids.push(orbiter.id);
      }
    }
    this.#attempts = attempts;
    return places;
  }

  #findRoom(orbiter: Orbiter, scale: Scale, taken: readonly Box[]) {
    const last = this.#attempts.get(orbiter.id) ?? 0;
    const others = Array.from({ length: TRIES }, (_, attempt) => attempt);
    for (const attempt of [last, ...others]) {
      const position = positionOf(orbiter, attempt);
      const box = boxAt(position, orbiter.name, scale);
      const isInside = box.x >= box.width / 2 && box.x <= 100 - box.width / 2;
      if (isInside && !taken.some((other) => overlap(box, other))) {
        return { attempt, position, box };
      }
    }
    return undefined;
  }
}

function positionOf(orbiter: Orbiter, attempt: number): { x: number; y: number } {
  const angle = ((orbiter.id * GOLDEN_ANGLE + turn(attempt)) * Math.PI) / 180;
  const distance = distanceOf(orbiter.secondsSinceHandshake);
  return { x: CENTER + distance * Math.cos(angle), y: CENTER + distance * Math.sin(angle) };
}

/** Names are above their dot in the upper half, and below it in the lower. */
function boxAt({ x, y }: { x: number; y: number }, name: string, scale: Scale): Box {
  const width = Math.min(name.length, scale.longestName) * scale.letter + 2 * MARGIN;
  const direction = y < CENTER ? -1 : 1;
  return { x, y: y + (direction * scale.height) / 4, width, height: scale.height };
}

function joinNearest(places: readonly Place[], { x, y }: { x: number; y: number }): Place {
  const distance = (place: Place) => Math.hypot(place.x - x, place.y - y);
  return places.reduce((nearest, place) => (distance(place) < distance(nearest) ? place : nearest));
}
