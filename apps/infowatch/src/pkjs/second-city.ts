/**
 * Daylight saving starts and ends on the first Sunday on or after a day:
 * [month (0-11), day, hour]. Hours are in the city's standard time, or in UTC
 * when `utc` is set.
 */
interface DstRule {
    start: [number, number, number];
    end: [number, number, number];
    utc?: boolean;
}

interface City {
    name: string;
    /** IANA time zone, used as the setting's value. */
    zone: string;
    /** Label suggested for the watch (at most 7 characters). */
    label: string;
    /** Standard UTC offset in minutes. */
    offset: number;
    dst?: DstRule;
}

/** Value of the city setting when the user picks a fixed UTC offset instead. */
const CUSTOM = 'custom';

// Written out because PebbleKit JS does not always have Intl (the emulator
// does not), so it cannot look time zones up.
const EU: DstRule = { start: [2, 25, 1], end: [9, 25, 1], utc: true };
const US: DstRule = { start: [2, 8, 2], end: [10, 1, 1] };
const AU: DstRule = { start: [9, 1, 2], end: [3, 1, 2] };
const NZ: DstRule = { start: [8, 24, 2], end: [3, 1, 2] };
const CL: DstRule = { start: [8, 2, 4], end: [3, 2, 3], utc: true };

const CITIES: City[] = [
    { name: 'Amsterdam', zone: 'Europe/Amsterdam', label: 'AMS', offset: 60, dst: EU },
    { name: 'Athens', zone: 'Europe/Athens', label: 'ATH', offset: 120, dst: EU },
    { name: 'Auckland', zone: 'Pacific/Auckland', label: 'AKL', offset: 720, dst: NZ },
    { name: 'Bangkok', zone: 'Asia/Bangkok', label: 'BKK', offset: 420 },
    { name: 'Beijing', zone: 'Asia/Shanghai', label: 'BJS', offset: 480 },
    { name: 'Berlin', zone: 'Europe/Berlin', label: 'BER', offset: 60, dst: EU },
    { name: 'Bogota', zone: 'America/Bogota', label: 'BOG', offset: -300 },
    { name: 'Buenos Aires', zone: 'America/Argentina/Buenos_Aires', label: 'BUE', offset: -180 },
    { name: 'Cape Town', zone: 'Africa/Johannesburg', label: 'CPT', offset: 120 },
    { name: 'Chicago', zone: 'America/Chicago', label: 'CHI', offset: -360, dst: US },
    { name: 'Copenhagen', zone: 'Europe/Copenhagen', label: 'CPH', offset: 60, dst: EU },
    { name: 'Delhi', zone: 'Asia/Kolkata', label: 'DEL', offset: 330 },
    { name: 'Denver', zone: 'America/Denver', label: 'DEN', offset: -420, dst: US },
    { name: 'Dubai', zone: 'Asia/Dubai', label: 'DXB', offset: 240 },
    { name: 'Dublin', zone: 'Europe/Dublin', label: 'DUB', offset: 0, dst: EU },
    { name: 'Helsinki', zone: 'Europe/Helsinki', label: 'HEL', offset: 120, dst: EU },
    { name: 'Ho Chi Minh City', zone: 'Asia/Ho_Chi_Minh', label: 'SGN', offset: 420 },
    { name: 'Hong Kong', zone: 'Asia/Hong_Kong', label: 'HKG', offset: 480 },
    { name: 'Honolulu', zone: 'Pacific/Honolulu', label: 'HNL', offset: -600 },
    { name: 'Istanbul', zone: 'Europe/Istanbul', label: 'IST', offset: 180 },
    { name: 'Jakarta', zone: 'Asia/Jakarta', label: 'JKT', offset: 420 },
    { name: 'Karachi', zone: 'Asia/Karachi', label: 'KHI', offset: 300 },
    { name: 'Kathmandu', zone: 'Asia/Kathmandu', label: 'KTM', offset: 345 },
    { name: 'Lagos', zone: 'Africa/Lagos', label: 'LOS', offset: 60 },
    { name: 'Lisbon', zone: 'Europe/Lisbon', label: 'LIS', offset: 0, dst: EU },
    { name: 'London', zone: 'Europe/London', label: 'LON', offset: 0, dst: EU },
    { name: 'Los Angeles', zone: 'America/Los_Angeles', label: 'LA', offset: -480, dst: US },
    { name: 'Madrid', zone: 'Europe/Madrid', label: 'MAD', offset: 60, dst: EU },
    { name: 'Manila', zone: 'Asia/Manila', label: 'MNL', offset: 480 },
    { name: 'Mexico City', zone: 'America/Mexico_City', label: 'MEX', offset: -360 },
    { name: 'Moscow', zone: 'Europe/Moscow', label: 'MOW', offset: 180 },
    { name: 'Nairobi', zone: 'Africa/Nairobi', label: 'NBO', offset: 180 },
    { name: 'New York', zone: 'America/New_York', label: 'NYC', offset: -300, dst: US },
    { name: 'Paris', zone: 'Europe/Paris', label: 'PAR', offset: 60, dst: EU },
    { name: 'Perth', zone: 'Australia/Perth', label: 'PER', offset: 480 },
    { name: 'Rome', zone: 'Europe/Rome', label: 'ROM', offset: 60, dst: EU },
    { name: 'Santiago', zone: 'America/Santiago', label: 'SCL', offset: -240, dst: CL },
    { name: 'Sao Paulo', zone: 'America/Sao_Paulo', label: 'SAO', offset: -180 },
    { name: 'Seoul', zone: 'Asia/Seoul', label: 'SEL', offset: 540 },
    { name: 'Singapore', zone: 'Asia/Singapore', label: 'SIN', offset: 480 },
    { name: 'Stockholm', zone: 'Europe/Stockholm', label: 'STO', offset: 60, dst: EU },
    { name: 'Sydney', zone: 'Australia/Sydney', label: 'SYD', offset: 600, dst: AU },
    { name: 'Taipei', zone: 'Asia/Taipei', label: 'TPE', offset: 480 },
    { name: 'Tokyo', zone: 'Asia/Tokyo', label: 'TYO', offset: 540 },
    { name: 'Toronto', zone: 'America/Toronto', label: 'YYZ', offset: -300, dst: US },
    { name: 'Vancouver', zone: 'America/Vancouver', label: 'YVR', offset: -420 }
];

/**
 * Moment a daylight saving change happens in a year.
 *
 * @param year Full year.
 * @param change Month, earliest day and hour of the change.
 * @returns Milliseconds, on the same clock as the rule's hour.
 */
function changeTime(year: number, change: [number, number, number]): number {
    const weekday = new Date(Date.UTC(year, change[0], change[1])).getUTCDay();
    return Date.UTC(year, change[0], change[1] + (7 - weekday) % 7, change[2]);
}

/**
 * UTC offset of a city, including daylight saving.
 *
 * @param city City to look up.
 * @param date Moment to look the offset up for.
 * @returns Offset in minutes.
 */
function cityOffset(city: City, date: Date): number {
    if (!city.dst) {
        return city.offset;
    }
    const time = date.getTime() + (city.dst.utc ? 0 : city.offset * 60000);
    const year = new Date(time).getUTCFullYear();
    const start = changeTime(year, city.dst.start);
    const end = changeTime(year, city.dst.end);
    // South of the equator, daylight saving runs over the new year.
    const active = start < end ? time >= start && time < end : time >= start || time < end;
    return city.offset + (active ? 60 : 0);
}

/**
 * Current UTC offset of the chosen second city.
 *
 * @param settings Current Clay settings.
 * @returns Offset in minutes.
 */
function currentOffset(settings: ClaySettings): number {
    const city = CITIES.filter(function(c) {
        return c.zone === settings.secondCity;
    })[0];
    return city ? cityOffset(city, new Date()) : parseInt(settings.secondCityOffset, 10) || 0;
}

export = { CUSTOM: CUSTOM, CITIES: CITIES, cityOffset: cityOffset, currentOffset: currentOffset };
