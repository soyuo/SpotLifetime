import { createContext, useContext } from "react";

export type SpotifyConnection = {
  clientId: string;
  setClientId: (value: string) => void;
  trackingEnabled: boolean;
  setTrackingEnabled: (value: boolean) => void;
  busy: boolean;
  message: string;
  connect: () => void;
  disconnect: () => void;
};

export const SpotifyContext = createContext<SpotifyConnection>({ clientId: "", setClientId: () => {}, trackingEnabled: false, setTrackingEnabled: () => {}, busy: false, message: "", connect: () => {}, disconnect: () => {} });

export function useSpotify() {
  return useContext(SpotifyContext);
}
