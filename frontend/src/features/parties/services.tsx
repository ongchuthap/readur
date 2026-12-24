import { useMemo, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { AccountServices, IdKind, PartyFact, PartyKind, Service, ServiceCategory } from '../../types/generated';
import { ServiceMark } from '../../ui';
import {
  BadgePercent,
  Bitcoin,
  Business,
  Car,
  ChartCandlestick,
  ChatBubbleOutline,
  Cloud,
  Code,
  CreditCard,
  Favorite,
  Gamepad2,
  GraduationCap,
  Group,
  HandCoins,
  HeartPulse,
  HouseWifi,
  KeyRound,
  Landmark,
  Language,
  Mail,
  MessagesSquare,
  PenTool,
  Plane,
  Plug,
  ShoppingBag,
  Smartphone,
  Store,
  TreeDeciduous,
  Tv,
  Umbrella,
  Wallet,
  Work,
} from '../../ui/icons';
import { once } from './once';

/** The icons named in `services.json`. */
const ICONS: Record<string, typeof Business> = {
  'badge-percent': BadgePercent,
  bitcoin: Bitcoin,
  briefcase: Work,
  'building-2': Business,
  car: Car,
  'chart-candlestick': ChartCandlestick,
  cloud: Cloud,
  code: Code,
  'credit-card': CreditCard,
  'gamepad-2': Gamepad2,
  globe: Language,
  'graduation-cap': GraduationCap,
  'hand-coins': HandCoins,
  heart: Favorite,
  'heart-pulse': HeartPulse,
  'house-wifi': HouseWifi,
  'key-round': KeyRound,
  landmark: Landmark,
  mail: Mail,
  'message-circle': ChatBubbleOutline,
  'messages-square': MessagesSquare,
  'pen-tool': PenTool,
  plane: Plane,
  plug: Plug,
  'shopping-bag': ShoppingBag,
  smartphone: Smartphone,
  store: Store,
  'tree-deciduous': TreeDeciduous,
  tv: Tv,
  umbrella: Umbrella,
  users: Group,
  wallet: Wallet,
};

const loaded = once(() => partyService.services());
/** For tests. */
export const forgetServices = loaded.forget;

/** How many services are offered at a time. */
const OFFERED = 30;

/** Without accents, so that "dien luc" finds "Điện lực". */
const plain = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').replace(/[đĐ]/g, 'd').toLowerCase().trim();

/** How well a service answers what was typed: lower is better, null is not at all. */
function fit(service: Service, category: string, query: string): number | null {
  const names = [service.name, ...service.aliases].map(plain);
  if (names.includes(query)) return 0;
  if (names[0].startsWith(query)) return 1;
  if (names.some((name) => name.startsWith(query))) return 2;
  if (names.some((name) => name.includes(` ${query}`))) return 3;
  if (plain(category).includes(query)) return 4;
  return null;
}

/** "Google (Gmail, Drive, Photos…)" is Google where there is little room. */
export const shortName = (name: string) => name.replace(/ \(.*\)$/, '');

export interface Services {
  find: (key: string | null | undefined) => Service | undefined;
  categories: readonly ServiceCategory[];
  categoryOf: (service: Service | undefined) => ServiceCategory | undefined;
  nameOfCategory: (category: ServiceCategory) => string;
  /** Those to choose from: the usual ones, or what fits what was typed. */
  offered: (kind: PartyKind, query: string, field?: string | null) => Service[];
  /** What tells one account of a service from another: "Số điện thoại, tên người dùng". */
  identifiedBy: (service: Service) => string;
  mark: (service: Service | undefined) => ReactNode;
  /** The service of an account, or what it is recorded as when that is not known or hidden. */
  nameOf: (fact: PartyFact) => string | null;
}

/** Every online service there is. Null until loaded. */
export function useServices(): Services | null {
  const { i18n } = useTranslation();
  const data = loaded.use();
  const isVietnamese = (i18n.language ?? '').startsWith('vi');
  return useMemo(() => (data ? read(data, isVietnamese) : null), [data, isVietnamese]);
}

function read({ services, categories, id_kinds }: AccountServices, isVietnamese: boolean): Services {
  const say = (label: { vi: string; en: string }) => (isVietnamese ? label.vi : label.en);
  const byKey = new Map(services.map((s) => [s.key, s]));
  const category = new Map(categories.map((c) => [c.key, c]));
  const kinds = new Map<IdKind, string>(id_kinds.map((k) => [k.key, say(k)]));
  const find: Services['find'] = (key) => (key ? byKey.get(key) : undefined);
  const categoryOf: Services['categoryOf'] = (service) => (service ? category.get(service.category) : undefined);
  return {
    find,
    categories,
    categoryOf,
    nameOfCategory: say,
    offered: (kind, typed, field) => {
      const query = plain(typed);
      const possible = services.filter((s) => s.kinds.includes(kind) && (!field || categoryOf(s)?.field === field));
      if (!query) return possible.filter((s) => s.common && !s.closed).slice(0, OFFERED);
      return possible
        .flatMap((service) => {
          const rank = fit(service, say(categoryOf(service) ?? { vi: '', en: '' }), query);
          return rank === null ? [] : [{ service, rank: rank * 2 + (service.common ? 0 : 1) }];
        })
        .sort((a, b) => a.rank - b.rank)
        .slice(0, OFFERED)
        .map(({ service }) => service);
    },
    identifiedBy: ({ id, also }) => {
      const names = [id, ...also].map((kind) => kinds.get(kind) ?? kind);
      return names.map((name, i) => (i ? name.charAt(0).toLowerCase() + name.slice(1) : name)).join(', ');
    },
    mark: (service) => {
      const Icon = ICONS[categoryOf(service)?.icon ?? ''] ?? Language;
      return <ServiceMark icon={service?.icon} fallback={<Icon fontSize="inherit" />} />;
    },
    nameOf: (fact) => {
      const service = find(fact.service);
      return (service?.generic ? fact.issuer : null) ?? service?.name ?? fact.issuer;
    },
  };
}
